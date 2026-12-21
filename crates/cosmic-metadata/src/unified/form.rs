//! 表单元数据转换：页面（根视图/模板视图）、控件树、控件 props 与页面关系。

use roxmltree::Node;
use serde_json::{Map, Value};

use super::entity::EntityIndex;
use super::plugins::control_plugins;
use super::rules::{convert_rules, rules_container};
use super::util::{
    JsonMap, bool_text, int_text, json_text, kids, node_text, obj, put_array, put_array_always,
    put_bool, put_int, put_object, put_str, put_true, text,
};

/// 表单转换产物：页面、视图统计与页面级关系。
pub struct FormOutput {
    pub pages: Vec<Value>,
    pub views: Vec<Value>,
    pub control_count: usize,
    pub plugin_count: usize,
    pub rule_count: usize,
    pub rule_ids: Vec<String>,
    pub relations: Vec<Value>,
}

/// 表单头信息（文档 identity/classification 来源）。
pub struct FormHeader {
    pub key: Option<String>,
    pub name: Option<String>,
    pub id: Option<String>,
    pub entity_id: Option<String>,
    pub biz_app_id: Option<String>,
    pub parent_id: Option<String>,
    pub master_id: Option<String>,
    pub inherit_path: Option<String>,
    pub dev_type: Option<String>,
    pub isv: Option<String>,
    pub enable_global_ext_limits: Option<bool>,
    pub language: Option<String>,
    pub mode_type: Option<String>,
}

/// 提取表单头信息（标识、名称、实体引用等）。
pub fn header(root: Node<'_, '_>) -> FormHeader {
    let language = text(root, "Language").or_else(|| {
        let items = root.children().find(|c| c.tag_name().name() == "Items")?;
        let shell = kids(items).find(|n| text(*n, "ParentId").is_none())?;
        text(shell, "Language")
    });
    FormHeader {
        key: text(root, "Key"),
        name: text(root, "Name"),
        id: text(root, "Id"),
        entity_id: text(root, "EntityId"),
        biz_app_id: text(root, "BizappId"),
        parent_id: text(root, "ParentId"),
        master_id: text(root, "MasterId"),
        inherit_path: text(root, "InheritPath"),
        dev_type: text(root, "DevType"),
        isv: text(root, "Isv"),
        enable_global_ext_limits: text(root, "EnableGlobalExtLimits").and_then(|v| bool_text(&v)),
        language,
        mode_type: text(root, "ModelType"),
    }
}

/// 判定根标签是否为 `FormMetadata`。
pub fn is_form_root(tag: &str) -> bool {
    tag == "FormMetadata"
}

/// 视图类型推导。
pub fn view_for(mode_type: Option<&str>, origin: &str) -> &'static str {
    match origin {
        "ListMeta" => "pcList",
        "MobMeta" => "mobForm",
        "MobListMeta" => "mobList",
        _ => {
            if mode_type == Some("MobileBillFormModel") {
                "mobForm"
            } else {
                "pcForm"
            }
        }
    }
}

/// 模板起源标签。
pub fn template_origin(tag: &str) -> Option<&'static str> {
    match tag {
        "ListMeta" => Some("ListMeta"),
        "MobMeta" => Some("MobMeta"),
        "MobListMeta" => Some("MobListMeta"),
        _ => None,
    }
}

struct PageBuild {
    value: Value,
    view: String,
    mode_type: Option<String>,
    origin: String,
    control_count: usize,
    plugin_count: usize,
    rule_count: usize,
    rule_ids: Vec<String>,
    control_ids: Vec<String>,
}

/// 转换表单根为页面集合。
pub fn convert_form(
    root: Node<'_, '_>,
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
) -> FormOutput {
    let root_header = header(root);
    let root_entity_id = root_header.entity_id.clone();

    let mut builds = Vec::new();
    let root_mode = root.children().find(|c| c.tag_name().name() == "ModelType");
    let root_view = view_for(root_mode.and_then(node_text).as_deref(), "root");
    let root_id = format!(
        "{}:{}",
        root_view,
        root_header.key.clone().unwrap_or_default()
    );
    if let Some(page) = build_page(
        root,
        root_view,
        "root",
        root_entity_id.clone(),
        false,
        &root_id,
        index,
        main_entity_id,
    ) {
        builds.push(page);
    }

    let mut templates = Vec::new();
    for control in root.descendants() {
        let tag = control.tag_name().name();
        let Some(origin) = template_origin(tag) else {
            continue;
        };
        let Some(fm) = control
            .children()
            .find(|c| c.tag_name().name() == "FormMetadata")
        else {
            continue;
        };
        let template_header = header(fm);
        let own_entity = template_header.entity_id.clone();
        let entity_from_template = own_entity.is_some();
        let entity_id = own_entity.clone().or_else(|| root_entity_id.clone());
        let view = view_for(template_header.mode_type.as_deref(), origin);
        let mut page_id = format!(
            "{}:{}",
            view,
            template_header.key.clone().unwrap_or_default()
        );
        if builds.iter().chain(templates.iter()).any(|p: &PageBuild| {
            p.value.get("id").and_then(Value::as_str) == Some(page_id.as_str())
        }) {
            page_id.push(':');
            page_id.push_str(template_header.id.as_deref().unwrap_or(""));
        }
        if let Some(page) = build_page(
            fm,
            view,
            origin,
            entity_id,
            entity_from_template,
            &page_id,
            index,
            main_entity_id,
        ) {
            templates.push(page);
        }
    }
    templates.sort_by_key(|page| match page.origin.as_str() {
        "ListMeta" => 0,
        "MobMeta" => 1,
        "MobListMeta" => 2,
        _ => 3,
    });

    let root_page_id = builds
        .first()
        .and_then(|p| p.value.get("id").and_then(Value::as_str))
        .map(str::to_string);

    let mut relations = Vec::new();
    for page in builds.iter().chain(templates.iter()) {
        let page_id = page.value.get("id").and_then(Value::as_str).unwrap_or("");
        let entity_id = page
            .value
            .get("entityId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let inherited = page.origin == "root"
            || page
                .value
                .get("entityFromTemplate")
                .and_then(Value::as_bool)
                != Some(true);
        let via = if page.origin == "root" || inherited {
            if page.origin == "root" {
                "FormMetadata/EntityId"
            } else {
                "FormMetadata/EntityId(inherited)"
            }
        } else {
            "FormMetadata/EntityId"
        };
        let mut relation = Map::new();
        relation.insert("type".into(), Value::String("pageEntity".into()));
        relation.insert("from".into(), Value::String(format!("page:{}", page_id)));
        relation.insert("to".into(), Value::String(format!("entity:{}", entity_id)));
        relation.insert("via".into(), Value::String(via.into()));
        relation.insert(
            "resolved".into(),
            Value::Bool(Some(entity_id) == main_entity_id),
        );
        relations.push(obj(relation));
    }
    if let Some(root_id) = &root_page_id {
        for page in &templates {
            let page_id = page.value.get("id").and_then(Value::as_str).unwrap_or("");
            let mut relation = Map::new();
            relation.insert("type".into(), Value::String("pageTemplate".into()));
            relation.insert("from".into(), Value::String(format!("page:{}", root_id)));
            relation.insert("to".into(), Value::String(format!("page:{}", page_id)));
            relation.insert("via".into(), Value::String(page.origin.clone()));
            relations.push(obj(relation));
        }
    }
    // control 级关系按页面顺序与控件先序输出
    for page in builds.iter().chain(templates.iter()) {
        collect_control_relations(&page.value, page, index, main_entity_id, &mut relations);
    }

    let mut pages = Vec::new();
    let mut views = Vec::new();
    let mut control_count = 0;
    let mut plugin_count = 0;
    let mut rule_count = 0;
    let mut rule_ids = Vec::new();
    for page in builds.into_iter().chain(templates) {
        control_count += page.control_count;
        plugin_count += page.plugin_count;
        rule_count += page.rule_count;
        rule_ids.extend(page.rule_ids.clone());
        let mut view = Map::new();
        view.insert("view".into(), Value::String(page.view.clone()));
        put_str(&mut view, "modeType", page.mode_type.clone());
        view.insert("origin".into(), Value::String(page.origin.clone()));
        view.insert("controls".into(), Value::Number(page.control_count.into()));
        view.insert("included".into(), Value::Number(page.control_count.into()));
        views.push(obj(view));
        pages.push(page.value);
    }
    FormOutput {
        pages,
        views,
        control_count,
        plugin_count,
        rule_count,
        rule_ids,
        relations,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_page(
    fm: Node<'_, '_>,
    view: &str,
    origin: &str,
    entity_id: Option<String>,
    entity_from_template: bool,
    page_id: &str,
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
) -> Option<PageBuild> {
    let fm_header = header(fm);
    let items = fm.children().find(|c| c.tag_name().name() == "Items");
    let mut nodes: Vec<Node> = items.map(|items| kids(items).collect()).unwrap_or_default();
    if nodes.is_empty() {
        return None;
    }
    let root_pos = nodes
        .iter()
        .position(|n| text(*n, "ParentId").is_none())
        .unwrap_or(0);
    let root_node = nodes.remove(root_pos);
    let layout_root = text(root_node, "Id").unwrap_or_default();

    let mut control_count = 0usize;
    let mut plugin_count = 0usize;
    let mut rule_count = 0usize;
    let mut rule_ids = Vec::new();
    let mut control_ids = Vec::new();
    let layout = build_control(
        root_node,
        &mut nodes,
        page_id,
        index,
        main_entity_id,
        &mut control_count,
        &mut plugin_count,
        &mut rule_count,
        &mut rule_ids,
        &mut control_ids,
    );
    // 扩展表单可能只包含新增控件，其 ParentId 指向基础表单中的容器；
    // 这些控件无法挂入当前控件树，按原样保留在 orphanControls 中。
    let mut orphan_controls = Vec::new();
    while !nodes.is_empty() {
        let node = nodes.remove(0);
        orphan_controls.push(orphan_control(
            node,
            &mut nodes,
            page_id,
            index,
            main_entity_id,
            &mut control_count,
            &mut plugin_count,
            &mut rule_count,
            &mut rule_ids,
            &mut control_ids,
        ));
    }

    let mut page = Map::new();
    page.insert("id".into(), Value::String(page_id.to_string()));
    page.insert("view".into(), Value::String(view.to_string()));
    page.insert("origin".into(), Value::String(origin.to_string()));
    put_str(&mut page, "modeType", fm_header.mode_type.clone());
    put_str(&mut page, "key", fm_header.key.clone());
    let page_name = fm_header.name.clone().or_else(|| fm_header.key.clone());
    put_str(&mut page, "name", page_name);
    if let Some(entity_id) = entity_id {
        page.insert("entityId".into(), Value::String(entity_id));
    }
    page.insert("layoutRoot".into(), Value::String(layout_root));
    page.insert("layout".into(), layout);
    if !orphan_controls.is_empty() {
        put_array_always(&mut page, "orphanControls", orphan_controls);
    }
    if origin != "root" {
        page.insert(
            "entityFromTemplate".into(),
            Value::Bool(entity_from_template),
        );
    }
    Some(PageBuild {
        value: obj(page),
        view: view.to_string(),
        mode_type: fm_header.mode_type,
        origin: origin.to_string(),
        control_count,
        plugin_count,
        rule_count,
        rule_ids,
        control_ids,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_control(
    node: Node<'_, '_>,
    pool: &mut Vec<Node<'_, '_>>,
    page_id: &str,
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
    control_count: &mut usize,
    plugin_count: &mut usize,
    rule_count: &mut usize,
    rule_ids: &mut Vec<String>,
    control_ids: &mut Vec<String>,
) -> Value {
    *control_count += 1;
    let id = text(node, "Id");
    if let Some(id) = &id {
        control_ids.push(id.clone());
    }
    let mut map = Map::new();
    put_str(&mut map, "id", id);
    put_str(&mut map, "key", text(node, "Key"));
    put_str(&mut map, "name", text(node, "Name"));
    map.insert(
        "kind".into(),
        Value::String(node.tag_name().name().to_string()),
    );
    if let Some(value) = text(node, "Index").and_then(|v| int_text(&v)) {
        put_int(&mut map, "index", Some(value));
    }
    let bind = convert_bind(node);
    put_object(&mut map, "bind", bind);
    put_str(&mut map, "visible", text(node, "Visible"));
    put_str(&mut map, "lock", text(node, "Lock"));
    put_true(
        &mut map,
        "hidden",
        text(node, "Hidden").and_then(|v| bool_text(&v)),
    );
    put_true(
        &mut map,
        "invisible",
        text(node, "Invisible").and_then(|v| bool_text(&v)),
    );
    let props = convert_props(node);
    put_object(&mut map, "props", props);
    let plugins = control_plugins(node);
    if !plugins.is_empty() {
        *plugin_count += plugins.len();
        put_array(&mut map, "plugins", plugins);
    }
    let rules = match rules_container(node) {
        Some(container) => {
            let rules = convert_rules(container);
            *rule_count += rules.len();
            for rule in &rules {
                if let Some(id) = rule.get("id").and_then(Value::as_str) {
                    rule_ids.push(id.to_string());
                }
            }
            rules
        }
        None => Vec::new(),
    };
    if !rules.is_empty() {
        put_array(&mut map, "rules", rules);
    }

    let id_value = map
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut children = Vec::new();
    while let Some(cursor) = pool
        .iter()
        .position(|node| text(*node, "ParentId").as_deref() == Some(id_value.as_str()))
    {
        let child_node = pool.remove(cursor);
        children.push(build_control(
            child_node,
            pool,
            page_id,
            index,
            main_entity_id,
            control_count,
            plugin_count,
            rule_count,
            rule_ids,
            control_ids,
        ));
    }
    children.sort_by_key(control_index);
    let _ = (page_id, index, main_entity_id);
    put_array_always(&mut map, "children", children);
    obj(map)
}

/// 转换无法挂入控件树的控件：保留 `parentId` 引用与 XML 属性。
#[allow(clippy::too_many_arguments)]
fn orphan_control(
    node: Node<'_, '_>,
    pool: &mut Vec<Node<'_, '_>>,
    page_id: &str,
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
    control_count: &mut usize,
    plugin_count: &mut usize,
    rule_count: &mut usize,
    rule_ids: &mut Vec<String>,
    control_ids: &mut Vec<String>,
) -> Value {
    let parent_id = text(node, "ParentId");
    let mut attributes = Map::new();
    for attribute in node.attributes() {
        attributes.insert(
            attribute.name().to_string(),
            Value::String(attribute.value().to_string()),
        );
    }
    let mut control = build_control(
        node,
        pool,
        page_id,
        index,
        main_entity_id,
        control_count,
        plugin_count,
        rule_count,
        rule_ids,
        control_ids,
    );
    if let Value::Object(map) = &mut control {
        if let Some(parent_id) = parent_id {
            map.insert("parentId".into(), Value::String(parent_id));
        }
        if !attributes.is_empty() {
            map.insert("xmlAttributes".into(), obj(attributes));
        }
    }
    control
}

fn control_index(control: &Value) -> (bool, i64) {
    match control.get("index").and_then(Value::as_i64) {
        Some(index) => (false, index),
        None => (true, 0),
    }
}

fn convert_bind(node: Node<'_, '_>) -> JsonMap {
    let mut bind = Map::new();
    put_str(&mut bind, "fieldId", text(node, "FieldId"));
    put_str(&mut bind, "entryId", text(node, "EntryId"));
    let kind = node.tag_name().name();
    if kind == "BillListAp" || kind == "FilterContainerAp" {
        put_str(&mut bind, "entityId", text(node, "EntityId"));
    }
    put_str(&mut bind, "listFieldKey", text(node, "ListFieldId"));
    put_str(&mut bind, "fieldName", text(node, "FieldName"));
    put_str(&mut bind, "operationKey", text(node, "OperationKey"));
    put_str(&mut bind, "dataControlId", text(node, "DataControl"));
    bind
}

const SCALAR_PROPS: &[&str] = &[
    "advFormatString",
    "autoRowHeight",
    "autoTextWrap",
    "baseEntityId",
    "cardType",
    "clickable",
    "collapsible",
    "columnOrderAndFilter",
    "commitValidate",
    "containerType",
    "custom",
    "customeStyles",
    "dateConst",
    "dateSelectType",
    "defCollapse",
    "defValue",
    "defaultCollapse",
    "defaultView",
    "displayFormatString",
    "enableInheritProperty",
    "expandMore",
    "f7ListFormId",
    "f7MultipleSelect",
    "fireUpdEvt",
    "followTheme",
    "fontClass",
    "fullLine",
    "hasOperateIcon",
    "hyperlink",
    "imageKey",
    "imgWidth",
    "intervalTime",
    "labelStyle",
    "language",
    "layoutStyle",
    "listFormId",
    "listUserOption",
    "lockNewline",
    "mask",
    "maxAtmSize",
    "mobFieldPattern",
    "mustInput",
    "newFilter",
    "noDisplayScaleZero",
    "operationStyle",
    "order",
    "pageRow",
    "paginationHide",
    "pointerCursor",
    "position",
    "pullRefresh",
    "queryType",
    "quickSearchAll",
    "rowHeight",
    "seqColumnType",
    "showDevices",
    "showGridConfig",
    "showSelChexkbox",
    "showSelector",
    "showSeq",
    "showTitle",
    "showType",
    "sortField",
    "sortType",
    "splitPage",
    "splitPosition",
    "splitStyle",
    "subContainerMinHeight",
    "subContainerMinWidth",
    "sumWithFilter",
    "summary",
    "tabStyle",
    "textStyle",
    "toolbarLocation",
    "type",
    "zIndex",
];

const INT_PROPS: &[&str] = &["maxAtmSize", "pageRow"];

/// 默认值为 true 的布尔属性：false 也具有业务含义，需要保留。
const FALSE_KEEP: &[&str] = &[
    "showTitle",
    "defCollapse",
    "f7MultipleSelect",
    "quickSearchAll",
];

fn prop_node<'a, 'input>(node: Node<'a, 'input>, key: &str) -> Option<Node<'a, 'input>> {
    if let Some(found) = node.children().find(|c| c.tag_name().name() == key) {
        return Some(found);
    }
    let mut chars = key.chars();
    let first = chars.next()?;
    let capitalized: String = first.to_uppercase().collect::<String>() + chars.as_str();
    node.children().find(|c| c.tag_name().name() == capitalized)
}

fn convert_props(node: Node<'_, '_>) -> JsonMap {
    let mut props = Map::new();
    for key in SCALAR_PROPS {
        let Some(found) = prop_node(node, key) else {
            continue;
        };
        let Some(value) = node_text(found) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if INT_PROPS.contains(key) {
            if let Some(number) = int_text(&value) {
                put_int(&mut props, key, Some(number));
            }
            continue;
        }
        if value == "true" {
            put_bool(&mut props, key, Some(true));
            continue;
        }
        if value == "false" {
            if FALSE_KEEP.contains(key) {
                put_bool(&mut props, key, Some(false));
            }
            continue;
        }
        put_str(&mut props, key, Some(value));
    }
    if let Some(value) = convert_tips(node) {
        props.insert("tips".into(), value);
    }
    if let Some(value) = convert_dropdown_items(node) {
        props.insert("dropdownItems".into(), value);
    }
    if let Some(value) = convert_collapse_fields(node) {
        props.insert("collapseFields".into(), value);
    }
    if let Some(value) = node
        .children()
        .find(|c| c.tag_name().name() == "BatchSetFilter")
        .and_then(node_text)
        .and_then(|raw| json_text(&raw))
    {
        props.insert("batchSetFilter".into(), value);
    }
    if let Some(value) = convert_operation_bar(node) {
        props.insert("operationBar".into(), value);
    }
    if let Some(value) = convert_operation_columns(node) {
        props.insert("operationColumns".into(), value);
    }
    if let Some(value) = node
        .children()
        .find(|c| c.tag_name().name() == "ShowFilterFields")
        .and_then(node_text)
        .and_then(|raw| json_text(&raw))
    {
        props.insert("showFilterFields".into(), value);
    }
    if let Some(value) = convert_sort_fields(node) {
        props.insert("sortFields".into(), value);
    }
    if let Some(value) = convert_combo_items(node) {
        props.insert("options".into(), value);
    }
    props
}

fn convert_tips(node: Node<'_, '_>) -> Option<Value> {
    let container = node.children().find(|c| c.tag_name().name() == "CtlTips")?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "Tips")
        .map(|tip| {
            let mut item = Map::new();
            put_str(&mut item, "title", text(tip, "Title"));
            put_str(&mut item, "type", text(tip, "Type"));
            put_str(&mut item, "content", text(tip, "Content"));
            put_str(&mut item, "triggerType", text(tip, "TriggerType"));
            obj(item)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn convert_dropdown_items(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| c.tag_name().name() == "DropdownItems")?;
    let elements: Vec<Node> = kids(container).collect();
    if elements.is_empty() {
        let raw = node_text(container)?;
        let parsed = json_text(&raw)?;
        let Value::Array(items) = parsed else {
            return None;
        };
        let list: Vec<Value> = items
            .into_iter()
            .map(|item| {
                let Value::Object(source) = item else {
                    return item;
                };
                let mut out = Map::new();
                copy_str(&mut out, "id", &source, &["Id"]);
                copy_str(&mut out, "key", &source, &["Key"]);
                copy_str(&mut out, "title", &source, &["Title"]);
                copy_str(&mut out, "operationKey", &source, &["OperationKey"]);
                copy_str(&mut out, "visible", &source, &["Visible"]);
                copy_str(&mut out, "lock", &source, &["Lock"]);
                if let Some(index) = source.get("Index").and_then(Value::as_i64) {
                    put_int(&mut out, "index", Some(index));
                }
                if source.get("IsSwitch").and_then(Value::as_bool) == Some(true) {
                    out.insert("isSwitch".into(), Value::Bool(true));
                }
                if let Some(value) = source.get("_Type_") {
                    out.insert("_Type_".into(), value.clone());
                }
                obj(out)
            })
            .collect();
        return Some(Value::Array(list));
    }
    let list: Vec<Value> = elements
        .into_iter()
        .filter(|n| n.tag_name().name() == "DropdownItem")
        .map(|item| {
            let mut out = Map::new();
            put_str(&mut out, "id", text(item, "Id"));
            put_str(&mut out, "key", text(item, "Key"));
            put_str(&mut out, "title", text(item, "Title"));
            put_str(&mut out, "operationKey", text(item, "OperationKey"));
            put_str(&mut out, "visible", text(item, "Visible"));
            put_str(&mut out, "lock", text(item, "Lock"));
            put_int(
                &mut out,
                "index",
                text(item, "Index").and_then(|v| int_text(&v)),
            );
            put_true(
                &mut out,
                "isSwitch",
                text(item, "IsSwitch").and_then(|v| bool_text(&v)),
            );
            obj(out)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn copy_str(out: &mut JsonMap, key: &str, source: &Map<String, Value>, names: &[&str]) {
    for name in names {
        if let Some(Value::String(value)) = source.get(*name) {
            if !value.is_empty() {
                out.insert((*key).into(), Value::String(value.clone()));
            }
            return;
        }
    }
}

fn convert_collapse_fields(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| matches!(c.tag_name().name(), "CollapFields" | "CollapseFields"))?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "FieldId")
        .map(|field| {
            let mut item = Map::new();
            put_str(&mut item, "id", text(field, "Id"));
            put_str(&mut item, "name", text(field, "Name"));
            put_int(
                &mut item,
                "seq",
                text(field, "Seq").and_then(|v| int_text(&v)),
            );
            obj(item)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn convert_operation_bar(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| c.tag_name().name() == "CardOperationBar")?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "CardOperationBarItem")
        .map(|item| {
            let mut out = Map::new();
            put_str(&mut out, "id", text(item, "Id"));
            put_str(&mut out, "key", text(item, "Key"));
            put_str(&mut out, "name", text(item, "Name"));
            put_str(&mut out, "opKey", text(item, "OpKey"));
            put_str(&mut out, "visible", text(item, "Visible"));
            put_int(
                &mut out,
                "index",
                text(item, "Index").and_then(|v| int_text(&v)),
            );
            obj(out)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn convert_operation_columns(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| c.tag_name().name() == "OperationColItems")?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "OperationColItem")
        .map(|item| {
            let mut out = Map::new();
            put_str(&mut out, "operationKey", text(item, "operationKey"));
            put_str(&mut out, "operationName", text(item, "operationName"));
            put_str(&mut out, "id", text(item, "Id"));
            obj(out)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn convert_sort_fields(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| c.tag_name().name() == "SortSetting")?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "FieldSort")
        .map(|item| {
            let mut out = Map::new();
            put_str(&mut out, "fieldName", text(item, "FieldName"));
            put_str(&mut out, "sortType", text(item, "SortType"));
            obj(out)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn convert_combo_items(node: Node<'_, '_>) -> Option<Value> {
    let container = node
        .children()
        .find(|c| c.tag_name().name() == "ComboItems")?;
    let list: Vec<Value> = kids(container)
        .filter(|n| n.tag_name().name() == "ComboItem")
        .map(|item| {
            let mut out = Map::new();
            put_str(&mut out, "caption", text(item, "Caption"));
            put_str(&mut out, "value", text(item, "Value"));
            put_int(
                &mut out,
                "seq",
                text(item, "Seq").and_then(|v| int_text(&v)),
            );
            obj(out)
        })
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(Value::Array(list))
    }
}

fn collect_control_relations(
    page: &Value,
    build: &PageBuild,
    index: Option<&EntityIndex>,
    main_entity_id: Option<&str>,
    out: &mut Vec<Value>,
) {
    let page_id = page.get("id").and_then(Value::as_str).unwrap_or("");
    let control_ids: std::collections::HashSet<&str> =
        build.control_ids.iter().map(String::as_str).collect();
    fn walk(
        control: &Value,
        page_id: &str,
        control_ids: &std::collections::HashSet<&str>,
        index: Option<&EntityIndex>,
        main_entity_id: Option<&str>,
        out: &mut Vec<Value>,
    ) {
        let id = control.get("id").and_then(Value::as_str).unwrap_or("");
        let from = format!("control:{}/{}", page_id, id);
        if let Some(bind) = control.get("bind").and_then(Value::as_object) {
            for (key, rel_type, via, prefix) in [
                ("fieldId", "controlField", "FieldId", "field"),
                ("entryId", "controlEntry", "EntryId", "entry"),
                ("entityId", "controlEntity", "EntityId", "entity"),
                ("listFieldKey", "listColumnField", "ListFieldId", "fieldKey"),
                ("fieldName", "controlFilterField", "FieldName", "fieldKey"),
                (
                    "operationKey",
                    "controlOperation",
                    "OperationKey",
                    "operation",
                ),
                (
                    "dataControlId",
                    "controlDataControl",
                    "DataControl",
                    "control",
                ),
            ] {
                let Some(Value::String(value)) = bind.get(key) else {
                    continue;
                };
                if value.is_empty() {
                    continue;
                }
                let to = match prefix {
                    "control" => format!("control:{}/{}", page_id, value),
                    _ => format!("{}:{}", prefix, value),
                };
                let resolved = match prefix {
                    "field" => index.map(|i| i.field_ids.contains(value)).unwrap_or(false),
                    "entry" => index.map(|i| i.entry_ids.contains(value)).unwrap_or(false),
                    "entity" => Some(value.as_str()) == main_entity_id,
                    "fieldKey" => index.map(|i| i.field_keys.contains(value)).unwrap_or(false),
                    "operation" => index
                        .map(|i| i.operation_keys.contains(value))
                        .unwrap_or(false),
                    "control" => control_ids.contains(value.as_str()),
                    _ => false,
                };
                let mut relation = Map::new();
                relation.insert("type".into(), Value::String(rel_type.into()));
                relation.insert("from".into(), Value::String(from.clone()));
                relation.insert("to".into(), Value::String(to));
                relation.insert("via".into(), Value::String(via.into()));
                relation.insert("resolved".into(), Value::Bool(resolved));
                out.push(obj(relation));
            }
        }
        if let Some(children) = control.get("children").and_then(Value::as_array) {
            for child in children {
                walk(child, page_id, control_ids, index, main_entity_id, out);
            }
        }
    }
    if let Some(layout) = page.get("layout") {
        walk(layout, page_id, &control_ids, index, main_entity_id, out);
    }
}
