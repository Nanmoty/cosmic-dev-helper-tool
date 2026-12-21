//! 统一元数据 JSON 文档：表单元数据、实体元数据、本地部署元数据的统一组装。
//!
//! 文档结构（详见 `docs/design/元数据统一JSON结构设计.md`）：
//! `docId / meta / identity / classification / businessObjects / pages / relations / extensions`。

pub mod entity;
pub mod field;
pub mod form;
pub mod local;
pub mod plugins;
pub mod rules;
pub mod util;

use cosmic_common::CosmicError;
use roxmltree::Document;
use serde_json::{Map, Value};

use entity::{EntityIndex, EntityOutput, convert_entity, is_entity_root};
use form::{convert_form, is_form_root};
use util::{JsonMap, bool_text, obj, put_array_always, put_bool, put_int, put_str};

/// 元数据源：本地路径（或在线标识）与 XML 内容。
pub struct MetaSource {
    pub path: String,
    pub content: String,
}

const SCHEMA_VERSION: &str = "1.0.0";

/// 部署文档与普通文档共用的模式版本。
pub(crate) const fn schema_version() -> &'static str {
    SCHEMA_VERSION
}

/// 按源根标签自动分派并组装统一文档。
pub fn convert(sources: &[MetaSource]) -> Result<Value, CosmicError> {
    let mut form_doc = None;
    let mut entity_doc = None;
    let mut deploy_doc = None;
    for source in sources {
        let parsed = Document::parse(&source.content).map_err(|err| {
            CosmicError::internal(format!("failed to parse XML source {}: {err}", source.path))
                .with_details(serde_json::json!({"path": source.path}))
        })?;
        let root = parsed.root_element();
        let tag = root.tag_name().name();
        if is_form_root(tag) {
            form_doc = Some((parsed, source));
        } else if is_entity_root(tag) {
            entity_doc = Some((parsed, source));
        } else if local::is_deploy_root(tag) {
            deploy_doc = Some((parsed, source));
        } else {
            return Err(CosmicError::new(
                "CONFIG_INVALID",
                format!("unsupported metadata root tag {tag}"),
            )
            .with_details(serde_json::json!({"path": source.path, "rootTag": tag})));
        }
    }

    match (form_doc, entity_doc, deploy_doc) {
        (Some((form, form_src)), entity, None) => {
            build_form_document(form.root_element(), entity, form_src)
        }
        (None, Some((entity, entity_src)), None) => {
            build_entity_document(entity.root_element(), entity_src)
        }
        (None, None, Some((deploy, deploy_src))) => local::build_deploy_document(
            deploy.root_element(),
            &deploy_src.path,
            &deploy_src.content,
        ),
        _ => Err(CosmicError::new(
            "CONFIG_INVALID",
            "metadata sources must be a form(+entity), an entity, or a deploy document",
        )),
    }
}

/// 从表单元数据 XML 中解析实体元数据标识（`FormMetadata/EntityId`）。
///
/// 只读取表单根节点的实体引用，不使用模板页面或布局中的 `EntityId`。
pub fn form_entity_id(content: &str) -> Result<Option<String>, CosmicError> {
    let parsed = Document::parse(content).map_err(|err| {
        CosmicError::new("RESPONSE_INVALID_XML", format!("表单 XML 解析失败：{err}"))
            .with_details(serde_json::json!({ "error": err.to_string() }))
    })?;
    let root = parsed.root_element();
    let tag = root.tag_name().name();
    if !is_form_root(tag) {
        return Err(CosmicError::new(
            "UNSUPPORTED_METADATA_ROOT",
            format!("表单元数据根节点不是 FormMetadata：{tag}"),
        )
        .with_details(serde_json::json!({ "rootTag": tag })));
    }
    Ok(form::header(root).entity_id)
}

fn build_form_document(
    form_root: roxmltree::Node<'_, '_>,
    entity: Option<(Document<'_>, &MetaSource)>,
    form_source: &MetaSource,
) -> Result<Value, CosmicError> {
    let form_header = form::header(form_root);
    let entity_output = match &entity {
        Some((doc, _)) => convert_entity(doc.root_element()),
        None => None,
    };
    let main_entity_id = entity_output
        .as_ref()
        .and_then(|output| output.index.entity_id.clone());
    let form_output = convert_form(
        form_root,
        entity_output.as_ref().map(|output| &output.index),
        main_entity_id.as_deref(),
    );

    let mut sources_meta = vec![source_entry(&form_source.path, "FormMetadata", "form")];
    if let Some((_, entity_source)) = &entity {
        sources_meta.push(source_entry(
            &entity_source.path,
            "EntityMetadata",
            "entity",
        ));
    }

    let mut index = entity_output.as_ref().map(|o| o.index.clone());
    if let Some(index) = &mut index {
        index.extend_rules(form_output.rule_ids.iter().cloned());
    }

    let mut relations = form_output.relations;
    let mut extensions = Vec::new();
    let mut bo_stats = (0usize, 0usize, 0usize, 0usize, 0usize);
    if let Some(output) = &entity_output {
        relations.extend(build_field_relations(output, main_entity_id.as_deref()));
        relations.extend(build_ext_relations(
            index.as_ref(),
            main_entity_id.as_deref(),
            output,
        ));
        extensions = output.extensions.clone();
        bo_stats = business_object_stats(&output.value);
    }

    let stats = stats_value(
        if entity_output.is_some() { 1 } else { 0 },
        bo_stats.1,
        bo_stats.0,
        form_output.views.len(),
        form_output.control_count,
        bo_stats.2,
        relations.len(),
        form_output.plugin_count + bo_stats.3,
        form_output.rule_count + bo_stats.4,
    );

    let mut identity = Map::new();
    put_str(&mut identity, "key", form_header.key.clone());
    put_str(&mut identity, "name", form_header.name.clone());
    put_str(&mut identity, "id", form_header.id.clone());
    put_str(&mut identity, "entityId", form_header.entity_id.clone());
    put_str(&mut identity, "bizAppId", form_header.biz_app_id.clone());
    put_str(&mut identity, "parentId", form_header.parent_id.clone());
    put_str(&mut identity, "masterId", form_header.master_id.clone());
    put_str(
        &mut identity,
        "inheritPath",
        form_header.inherit_path.clone(),
    );
    put_str(&mut identity, "devType", form_header.dev_type.clone());
    put_str(&mut identity, "isv", form_header.isv.clone());
    put_bool(
        &mut identity,
        "enableGlobalExtLimits",
        form_header.enable_global_ext_limits,
    );
    put_str(&mut identity, "language", form_header.language.clone());

    let classification = classification_value(
        form_header.mode_type.clone(),
        "form",
        entity_output
            .as_ref()
            .and_then(|output| model_type_of(output.value.as_object()))
            .filter(|mode| Some(mode.as_str()) != form_header.mode_type.as_deref()),
        &form_output.views,
        entity_output.is_some(),
        !form_output.pages.is_empty(),
    );

    let doc_id = form_header
        .key
        .clone()
        .unwrap_or_else(|| form_source.path.clone());
    assemble_doc(
        doc_id,
        sources_meta,
        stats,
        identity,
        classification,
        entity_output.map(|o| o.value).into_iter().collect(),
        form_output.pages,
        relations,
        extensions,
    )
}

fn build_entity_document(
    root: roxmltree::Node<'_, '_>,
    source: &MetaSource,
) -> Result<Value, CosmicError> {
    let output = convert_entity(root).ok_or_else(|| {
        CosmicError::new(
            "METADATA_NOT_FOUND",
            "entity metadata has no main entity node",
        )
        .with_details(serde_json::json!({"path": source.path}))
    })?;
    let entity_id = output.index.entity_id.clone();
    let mut relations = build_field_relations(&output, entity_id.as_deref());
    relations.extend(build_ext_relations(
        Some(&output.index),
        entity_id.as_deref(),
        &output,
    ));
    let bo_stats = business_object_stats(&output.value);
    let stats = stats_value(
        1,
        bo_stats.1,
        bo_stats.0,
        0,
        0,
        bo_stats.2,
        relations.len(),
        bo_stats.3,
        bo_stats.4,
    );

    let mut identity = Map::new();
    put_str(&mut identity, "key", text_of(root, "Key"));
    put_str(&mut identity, "name", text_of(root, "Name"));
    put_str(&mut identity, "id", text_of(root, "Id"));
    put_str(&mut identity, "entityId", text_of(root, "Id"));
    put_str(&mut identity, "bizAppId", text_of(root, "BizappId"));
    put_str(&mut identity, "parentId", text_of(root, "ParentId"));
    put_str(&mut identity, "masterId", text_of(root, "MasterId"));
    put_str(&mut identity, "inheritPath", text_of(root, "InheritPath"));
    put_str(&mut identity, "devType", text_of(root, "DevType"));
    put_str(&mut identity, "isv", text_of(root, "Isv"));
    put_bool(
        &mut identity,
        "enableGlobalExtLimits",
        text_of(root, "EnableGlobalExtLimits").and_then(|v| bool_text(&v)),
    );

    let classification =
        classification_value(text_of(root, "ModelType"), "entity", None, &[], true, false);
    let doc_id = text_of(root, "Key")
        .or_else(|| text_of(root, "Id"))
        .unwrap_or_else(|| source.path.clone());
    assemble_doc(
        doc_id,
        vec![source_entry(&source.path, "EntityMetadata", "entity")],
        stats,
        identity,
        classification,
        vec![output.value],
        Vec::new(),
        relations,
        output.extensions,
    )
}

fn text_of(node: roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    util::text(node, name)
}

fn source_entry(path: &str, root_tag: &str, role: &str) -> Value {
    let mut map = Map::new();
    map.insert("path".into(), Value::String(path.to_string()));
    map.insert("rootTag".into(), Value::String(root_tag.to_string()));
    map.insert("role".into(), Value::String(role.to_string()));
    obj(map)
}

#[allow(clippy::too_many_arguments)]
fn stats_value(
    business_objects: usize,
    entries: usize,
    fields: usize,
    pages: usize,
    controls: usize,
    operations: usize,
    relations: usize,
    plugins: usize,
    rules: usize,
) -> Value {
    let mut map = Map::new();
    put_int(&mut map, "businessObjects", Some(business_objects as i64));
    put_int(&mut map, "entries", Some(entries as i64));
    put_int(&mut map, "fields", Some(fields as i64));
    put_int(&mut map, "pages", Some(pages as i64));
    put_int(&mut map, "controls", Some(controls as i64));
    put_int(&mut map, "operations", Some(operations as i64));
    put_int(&mut map, "relations", Some(relations as i64));
    put_int(&mut map, "operationsIncluded", Some(operations as i64));
    put_int(&mut map, "controlsIncluded", Some(controls as i64));
    put_int(&mut map, "plugins", Some(plugins as i64));
    put_int(&mut map, "rules", Some(rules as i64));
    obj(map)
}

fn classification_value(
    mode_type: Option<String>,
    role: &str,
    entity_mode_type: Option<String>,
    views: &[Value],
    has_entity_layer: bool,
    has_layout: bool,
) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "modeType", mode_type.clone());
    let domain = mode_type.as_deref().map(domain_for).unwrap_or("unknown");
    map.insert("domain".into(), Value::String(domain.into()));
    map.insert("role".into(), Value::String(role.into()));
    put_str(&mut map, "entityModeType", entity_mode_type);
    let view_names: Vec<Value> = views
        .iter()
        .filter_map(|view| view.get("view").and_then(Value::as_str))
        .map(|view| Value::String(view.to_string()))
        .collect();
    put_array_always(&mut map, "views", view_names);
    map.insert("hasEntityLayer".into(), Value::Bool(has_entity_layer));
    map.insert("hasLayout".into(), Value::Bool(has_layout));
    obj(map)
}

fn domain_for(mode_type: &str) -> &'static str {
    if mode_type.starts_with("ParameterFormModel") {
        return "parameter";
    }
    match mode_type {
        "BillFormModel" => "bill",
        "BaseFormModel" => "basedata",
        "DynamicFormModel" => "dynamic",
        "MobileBillFormModel" => "mobileBill",
        "WidgetFormModel" => "widget",
        "LogBillFormModel" => "logBill",
        "ReportFormModel" => "report",
        _ => "unknown",
    }
}

fn model_type_of(bo: Option<&Map<String, Value>>) -> Option<String> {
    let bo = bo?;
    bo.get("identity")
        .and_then(Value::as_object)
        .and_then(|identity| identity.get("modeType"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn business_object_stats(bo: &Value) -> (usize, usize, usize, usize, usize) {
    let Some(bo) = bo.as_object() else {
        return (0, 0, 0, 0, 0);
    };
    let fields = bo
        .get("fields")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
        + bo.get("entries")
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| {
                        entry
                            .get("fields")
                            .and_then(Value::as_array)
                            .map(Vec::len)
                            .unwrap_or(0)
                    })
                    .sum::<usize>()
            })
            .unwrap_or(0);
    let entries = bo
        .get("entries")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let operations = bo
        .get("operations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let operation_count = operations.len();
    let operation_plugins: usize = operations
        .iter()
        .map(|op| {
            op.get("plugins")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0)
        })
        .sum();
    let link_set_plugins = bo
        .get("capabilities")
        .and_then(Value::as_object)
        .and_then(|cap| cap.get("linkSet"))
        .and_then(Value::as_object)
        .and_then(|link| link.get("plugins"))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let plugins = operation_plugins + link_set_plugins;
    let rules = bo
        .get("rules")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
        + bo.get("entries")
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| {
                        entry
                            .get("rules")
                            .and_then(Value::as_array)
                            .map(Vec::len)
                            .unwrap_or(0)
                    })
                    .sum::<usize>()
            })
            .unwrap_or(0);
    (fields, entries, operation_count, plugins, rules)
}

fn build_field_relations(output: &EntityOutput, main_entity_id: Option<&str>) -> Vec<Value> {
    let mut relations = Vec::new();
    for (field_id, refs) in &output.field_relations {
        for (rel_type, via, target) in refs {
            let (to, resolved) = match *rel_type {
                "fieldBaseData" | "fieldRefBill" => (
                    format!("entity:{target}"),
                    Some(target.as_str()) == main_entity_id,
                ),
                _ => (
                    format!("field:{target}"),
                    output.index.field_ids.contains(target),
                ),
            };
            let mut relation = Map::new();
            relation.insert("type".into(), Value::String((*rel_type).into()));
            relation.insert("from".into(), Value::String(format!("field:{field_id}")));
            relation.insert("to".into(), Value::String(to));
            relation.insert("via".into(), Value::String((*via).into()));
            relation.insert("resolved".into(), Value::Bool(resolved));
            relations.push(obj(relation));
        }
    }
    relations
}

const ENTITY_SCOPE_PROPS: &[&str] = &[
    "MainOrg",
    "PkType",
    "PkFieldName",
    "BillStatus",
    "EntityTypeId",
];

fn build_ext_relations(
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
    output: &EntityOutput,
) -> Vec<Value> {
    let mut relations = Vec::new();
    for group in &output.extensions {
        let Some(group) = group.as_object() else {
            continue;
        };
        let ext_type = group.get("type").and_then(Value::as_str).unwrap_or("");
        let Some(items) = group.get("items").and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let item_id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let Some(props) = item.get("props").and_then(Value::as_array) else {
                continue;
            };
            for prop in props {
                let via = prop.get("id").and_then(Value::as_str).unwrap_or("");
                let lock_type = prop.get("lockType").and_then(Value::as_str);
                let mut relation = Map::new();
                relation.insert("type".into(), Value::String("extElementLock".into()));
                relation.insert("from".into(), Value::String(format!("ext:{ext_type}")));
                let (to, resolved, external, scope) = match ext_type {
                    "Field" => {
                        if ENTITY_SCOPE_PROPS.contains(&via) {
                            (
                                format!("entity:{}", main_entity_id.unwrap_or_default()),
                                true,
                                false,
                                true,
                            )
                        } else {
                            (
                                format!("field:{item_id}"),
                                index
                                    .map(|i| i.field_ids.contains(item_id))
                                    .unwrap_or(false),
                                false,
                                false,
                            )
                        }
                    }
                    "Operation" => (
                        format!("operation:{item_id}"),
                        index
                            .map(|i| i.operation_ids.contains(item_id))
                            .unwrap_or(false),
                        false,
                        false,
                    ),
                    "FormRule" => {
                        let resolved = index.map(|i| i.rule_ids.contains(item_id)).unwrap_or(false);
                        (format!("formRule:{item_id}"), resolved, !resolved, false)
                    }
                    other => (
                        format!("{}:{}", other.to_lowercase(), item_id),
                        false,
                        true,
                        false,
                    ),
                };
                relation.insert("to".into(), Value::String(to));
                relation.insert("via".into(), Value::String(via.to_string()));
                if let Some(lock_type) = lock_type {
                    relation.insert("lockType".into(), Value::String(lock_type.to_string()));
                }
                relation.insert("resolved".into(), Value::Bool(resolved));
                if external {
                    relation.insert("external".into(), Value::Bool(true));
                }
                if scope {
                    relation.insert("scope".into(), Value::String("entity".into()));
                }
                relations.push(obj(relation));
            }
        }
    }
    relations
}

#[allow(clippy::too_many_arguments)]
fn assemble_doc(
    doc_id: String,
    sources: Vec<Value>,
    stats: Value,
    identity: Map<String, Value>,
    classification: Value,
    business_objects: Vec<Value>,
    pages: Vec<Value>,
    relations: Vec<Value>,
    extensions: Vec<Value>,
) -> Result<Value, CosmicError> {
    let mut meta = Map::new();
    put_array_always(&mut meta, "sources", sources);
    meta.insert(
        "schemaVersion".into(),
        Value::String(SCHEMA_VERSION.to_string()),
    );
    meta.insert("truncated".into(), Value::Bool(false));
    meta.insert("stats".into(), stats);
    put_array_always(&mut meta, "views", views_from_pages(&pages));

    let mut doc = Map::new();
    doc.insert("docId".into(), Value::String(doc_id));
    doc.insert("meta".into(), obj(meta));
    doc.insert("identity".into(), obj(identity));
    doc.insert("classification".into(), classification);
    put_array_always(&mut doc, "businessObjects", business_objects);
    put_array_always(&mut doc, "pages", pages);
    put_array_always(&mut doc, "relations", relations);
    let mut ext = Map::new();
    if !extensions.is_empty() {
        put_array_always(&mut ext, "extElements", extensions);
    }
    doc.insert("extensions".into(), obj(ext));
    Ok(obj(doc))
}

fn views_from_pages(pages: &[Value]) -> Vec<Value> {
    let mut views = Vec::new();
    for page in pages {
        let mut view = JsonMap::new();
        put_str(
            &mut view,
            "view",
            page.get("view").and_then(Value::as_str).map(str::to_string),
        );
        put_str(
            &mut view,
            "modeType",
            page.get("modeType")
                .and_then(Value::as_str)
                .map(str::to_string),
        );
        put_str(
            &mut view,
            "origin",
            page.get("origin")
                .and_then(Value::as_str)
                .map(str::to_string),
        );
        if let Some(count) = page_control_count(page) {
            put_int(&mut view, "controls", Some(count as i64));
            put_int(&mut view, "included", Some(count as i64));
        }
        views.push(obj(view));
    }
    views
}

fn page_control_count(page: &Value) -> Option<usize> {
    fn count(control: &Value) -> usize {
        1 + control
            .get("children")
            .and_then(Value::as_array)
            .map(|children| children.iter().map(count).sum())
            .unwrap_or(0)
    }
    page.get("layout").map(count)
}

/// 精简摘要：供 Agent 快速判断文档要点，不包含完整字段列表与控件树。
pub fn summarize(document: &Value) -> Value {
    let mut summary = Map::new();
    if let Some(doc_id) = document.get("docId").and_then(Value::as_str) {
        put_str(&mut summary, "docId", Some(doc_id.to_string()));
    }
    if let Some(meta) = document.get("meta").and_then(Value::as_object) {
        if let Some(schema) = meta.get("schemaVersion") {
            summary.insert("schemaVersion".into(), schema.clone());
        }
        if let Some(stats) = meta.get("stats") {
            summary.insert("stats".into(), stats.clone());
        }
        if let Some(views) = meta.get("views") {
            summary.insert("views".into(), views.clone());
        }
    }
    if let Some(identity) = document.get("identity") {
        summary.insert("identity".into(), identity.clone());
    }
    if let Some(classification) = document.get("classification") {
        summary.insert("classification".into(), classification.clone());
    }
    let objects: Vec<Value> = document
        .get("businessObjects")
        .and_then(Value::as_array)
        .map(|objects| objects.iter().map(summarize_business_object).collect())
        .unwrap_or_default();
    put_array_always(&mut summary, "businessObjects", objects);
    if let Some(deploy) = document.get("deploy").and_then(Value::as_object) {
        summary.insert("deploy".into(), summarize_deploy(deploy));
    }
    obj(summary)
}

fn summarize_deploy(deploy: &Map<String, Value>) -> Value {
    let mut result = Map::new();
    let designs: Vec<Value> = deploy
        .get("designs")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(summarize_design).collect())
        .unwrap_or_default();
    put_array_always(&mut result, "designs", designs);
    obj(result)
}

fn summarize_design(item: &Value) -> Value {
    let mut design = Map::new();
    for key in ["role", "kind"] {
        if let Some(value) = item.get(key).and_then(Value::as_str) {
            design.insert(key.into(), Value::String(value.to_string()));
        }
    }
    if let Some(header) = item.get("design").and_then(Value::as_object) {
        for key in ["number", "id", "modelType", "entityId", "version"] {
            if let Some(value) = header.get(key) {
                design.insert(key.into(), value.clone());
            }
        }
    }
    if let Some(document) = item.get("document").and_then(Value::as_object) {
        if let Some(doc_id) = document.get("docId") {
            design.insert("docId".into(), doc_id.clone());
        }
        if let Some(objects) = document.get("businessObjects").and_then(Value::as_array) {
            let summary: Vec<Value> = objects.iter().map(summarize_business_object).collect();
            put_array_always(&mut design, "businessObjects", summary);
        }
    }
    obj(design)
}

fn summarize_business_object(object: &Value) -> Value {
    let mut summary = Map::new();
    for key in ["id", "key", "name", "kind"] {
        if let Some(value) = object.get(key).and_then(Value::as_str) {
            summary.insert(key.into(), Value::String(value.to_string()));
        }
    }
    if let Some(storage) = object.get("storage") {
        summary.insert("storage".into(), storage.clone());
    }
    let field_count = object
        .get("fields")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    summary.insert("fieldCount".into(), Value::from(field_count as u64));
    let entries: Vec<Value> = object
        .get("entries")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().map(summarize_entry).collect())
        .unwrap_or_default();
    put_array_always(&mut summary, "entries", entries);
    obj(summary)
}

fn summarize_entry(entry: &Value) -> Value {
    let mut summary = Map::new();
    for key in ["key", "name", "kind"] {
        if let Some(value) = entry.get(key).and_then(Value::as_str) {
            summary.insert(key.into(), Value::String(value.to_string()));
        }
    }
    if let Some(table) = entry
        .get("storage")
        .and_then(Value::as_object)
        .and_then(|storage| storage.get("tableName"))
    {
        summary.insert("tableName".into(), table.clone());
    }
    let field_count = entry
        .get("fields")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    summary.insert("fieldCount".into(), Value::from(field_count as u64));
    obj(summary)
}
