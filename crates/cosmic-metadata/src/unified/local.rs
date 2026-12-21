//! 本地部署元数据（.dym / DeployMetadata）转换。
//!
//! 部署文件由 DesignMetas 组成，每个设计项（DesignFormMeta / DesignEntityMeta）的
//! DataXml 内嵌完整元数据；转换时把同 Number 的表单与实体设计配对，复用统一文档
//! 转换器生成 `document`，部署文档本身只保留部署信息与设计清单。

use cosmic_common::CosmicError;
use roxmltree::Node;
use serde_json::{Map, Value};

use super::util::{
    bool_text, kids, obj, put_array_always, put_bool, put_int, put_object, put_str, text,
};

/// 部署文件根标签判定。
pub fn is_deploy_root(tag: &str) -> bool {
    tag == "DeployMetadata"
}

struct DesignItem {
    role: &'static str,
    kind: String,
    number: Option<String>,
    header: Value,
    data: Option<(usize, usize)>,
}

/// 构建部署文档。
pub fn build_deploy_document(
    root: Node<'_, '_>,
    path: &str,
    content: &str,
) -> Result<Value, CosmicError> {
    let design_metas = root
        .children()
        .find(|c| c.tag_name().name() == "DesignMetas");
    let mut designs: Vec<DesignItem> = Vec::new();
    if let Some(container) = design_metas {
        for node in kids(container) {
            let tag = node.tag_name().name();
            let (role, kind) = match tag {
                "DesignFormMeta" => ("form", tag),
                "DesignEntityMeta" => ("entity", tag),
                _ => continue,
            };
            let data = node
                .children()
                .find(|c| c.tag_name().name() == "DataXml")
                .and_then(|data| data.children().find(|c| c.is_element()))
                .map(|inner| {
                    let range = inner.range();
                    (range.start, range.end)
                });
            designs.push(DesignItem {
                role,
                kind: kind.to_string(),
                number: text(node, "Number"),
                header: design_header(node, role, kind),
                data,
            });
        }
    }

    // 先按 Number 配对表单与实体设计，保证结果与 DesignMetas 中的出现顺序无关。
    let mut paired_entity: Vec<Option<usize>> = vec![None; designs.len()];
    let mut entity_paired = vec![false; designs.len()];
    for (position, design) in designs.iter().enumerate() {
        if design.role != "form" {
            continue;
        }
        let Some(number) = &design.number else {
            continue;
        };
        if let Some(pair) = designs.iter().enumerate().position(|(index, other)| {
            !entity_paired[index]
                && other.role == "entity"
                && other.number.as_deref() == Some(number.as_str())
        }) {
            entity_paired[pair] = true;
            paired_entity[position] = Some(pair);
        }
    }

    let mut documents: Vec<Option<Value>> = vec![None; designs.len()];
    for (position, design) in designs.iter().enumerate() {
        if entity_paired[position] {
            continue;
        }
        let mut sources = Vec::new();
        if let Some((start, end)) = design.data {
            sources.push(super::MetaSource {
                path: format!(
                    "{}#{}/{}",
                    path,
                    design.number.clone().unwrap_or_default(),
                    design.kind
                ),
                content: content[start..end].to_string(),
            });
        }
        if let Some(pair) = paired_entity[position]
            && let Some((start, end)) = designs[pair].data
        {
            sources.push(super::MetaSource {
                path: format!(
                    "{}#{}/{}",
                    path,
                    designs[pair].number.clone().unwrap_or_default(),
                    designs[pair].kind
                ),
                content: content[start..end].to_string(),
            });
        }
        documents[position] = if sources.is_empty() {
            None
        } else {
            Some(super::convert(&sources)?)
        };
    }

    let mut deploy = Map::new();
    put_str(&mut deploy, "multilanguage", text(root, "Multilanguage"));
    put_str(&mut deploy, "masterId", text(root, "MasterId"));
    put_str(&mut deploy, "bizAppId", text(root, "BizappId"));
    put_str(&mut deploy, "id", text(root, "Id"));
    put_str(&mut deploy, "version", text(root, "Version"));
    put_str(&mut deploy, "bosVersion", text(root, "BOSVersion"));
    put_str(&mut deploy, "bizunitId", text(root, "BizunitId"));

    let mut form_count = 0usize;
    let mut entity_count = 0usize;
    let mut list = Vec::new();
    for (design, document) in designs.iter().zip(documents) {
        match design.role {
            "form" => form_count += 1,
            _ => entity_count += 1,
        }
        let mut item = Map::new();
        item.insert("role".into(), Value::String(design.role.to_string()));
        item.insert("kind".into(), Value::String(design.kind.clone()));
        item.insert("design".into(), design.header.clone());
        put_object(
            &mut item,
            "document",
            match document {
                Some(Value::Object(map)) => map,
                _ => Map::new(),
            },
        );
        list.push(obj(item));
    }
    put_array_always(&mut deploy, "designs", list);

    let doc_id = designs
        .iter()
        .find_map(|design| design.number.clone())
        .or_else(|| text(root, "Id"))
        .unwrap_or_else(|| path.to_string());

    let mut identity = Map::new();
    put_str(
        &mut identity,
        "key",
        designs.iter().find_map(|d| d.number.clone()),
    );
    put_str(&mut identity, "id", text(root, "Id"));
    put_str(&mut identity, "masterId", text(root, "MasterId"));
    put_str(&mut identity, "bizAppId", text(root, "BizappId"));
    put_str(&mut identity, "version", text(root, "Version"));
    put_str(&mut identity, "bosVersion", text(root, "BOSVersion"));
    put_str(&mut identity, "bizunitId", text(root, "BizunitId"));
    put_str(&mut identity, "language", text(root, "Multilanguage"));

    let mut classification = Map::new();
    classification.insert("domain".into(), Value::String("deploy".into()));
    classification.insert("role".into(), Value::String("deploy".into()));
    put_array_always(&mut classification, "views", Vec::new());
    classification.insert("hasEntityLayer".into(), Value::Bool(entity_count > 0));
    classification.insert("hasLayout".into(), Value::Bool(form_count > 0));

    let mut meta = Map::new();
    put_array_always(
        &mut meta,
        "sources",
        vec![{
            let mut source = Map::new();
            put_str(&mut source, "path", Some(path.to_string()));
            source.insert("rootTag".into(), Value::String("DeployMetadata".into()));
            source.insert("role".into(), Value::String("deploy".into()));
            obj(source)
        }],
    );
    meta.insert(
        "schemaVersion".into(),
        Value::String(super::schema_version().to_string()),
    );
    meta.insert("truncated".into(), Value::Bool(false));
    let mut stats = Map::new();
    put_int(&mut stats, "designs", Some(designs.len() as i64));
    put_int(&mut stats, "forms", Some(form_count as i64));
    put_int(&mut stats, "entities", Some(entity_count as i64));
    meta.insert("stats".into(), obj(stats));
    put_array_always(&mut meta, "views", Vec::new());

    let mut doc = Map::new();
    doc.insert("docId".into(), Value::String(doc_id));
    doc.insert("meta".into(), obj(meta));
    doc.insert("identity".into(), obj(identity));
    doc.insert("classification".into(), obj(classification));
    put_array_always(&mut doc, "businessObjects", Vec::new());
    put_array_always(&mut doc, "pages", Vec::new());
    put_array_always(&mut doc, "relations", Vec::new());
    let mut ext = Map::new();
    put_array_always(&mut ext, "extElements", Vec::new());
    doc.insert("extensions".into(), obj(ext));
    doc.insert("deploy".into(), obj(deploy));
    Ok(obj(doc))
}

fn design_header(node: Node<'_, '_>, role: &str, kind: &str) -> Value {
    let mut map = Map::new();
    map.insert("role".into(), Value::String(role.to_string()));
    map.insert("kind".into(), Value::String(kind.to_string()));
    put_str(&mut map, "number", text(node, "Number"));
    put_str(&mut map, "id", text(node, "Id"));
    put_str(&mut map, "modelType", text(node, "ModelType"));
    put_str(&mut map, "devType", text(node, "DevType"));
    put_str(&mut map, "isv", text(node, "Isv"));
    put_str(&mut map, "parentId", text(node, "ParentId"));
    put_str(&mut map, "masterId", text(node, "MasterId"));
    put_str(&mut map, "inheritPath", text(node, "InheritPath"));
    put_str(&mut map, "entityId", text(node, "EntityId"));
    put_str(&mut map, "version", text(node, "Version"));
    put_str(&mut map, "modifyDate", text(node, "ModifyDate"));
    put_str(&mut map, "modifierId", text(node, "ModifierId"));
    put_str(&mut map, "bizAppId", text(node, "BizappId"));
    put_bool(
        &mut map,
        "isvSign",
        text(node, "IsvSign").and_then(|value| bool_text(&value)),
    );
    obj(map)
}
