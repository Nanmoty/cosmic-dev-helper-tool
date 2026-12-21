//! 实体元数据转换：业务对象（主实体/单据体/操作/权限/能力）与实体索引。

use std::collections::HashSet;

use roxmltree::Node;
use serde_json::{Map, Value};

use super::field::{
    FieldRelation, convert_field, field_relations as field_relations_of, is_field_tag,
};
use super::plugins::operation_plugins;
use super::rules::{convert_rules, rules_container};
use super::util::{
    JsonMap, bool_text, child, int_text, json_text, kids, node_text, obj, put_array,
    put_array_always, put_bool, put_int, put_object, put_str, put_true, scalar_props, text,
};

const MAIN_ENTITY_TAGS: &[&str] = &[
    "BillEntity",
    "MainEntity",
    "BaseEntity",
    "ReportEntity",
    "ParameterEntity",
    "LogBillEntity",
];

/// 实体转换产物：业务对象 JSON + 供关系解析使用的实体索引。
pub struct EntityOutput {
    pub value: Value,
    pub index: EntityIndex,
    pub extensions: Vec<Value>,
    /// 字段关系（字段标识, [(关系类型, via, 目标)])，按字段出现顺序。
    pub field_relations: Vec<(String, Vec<FieldRelation>)>,
}

/// 实体内部标识索引（字段/单据体/操作/规则/主键/实体）。
#[derive(Clone, Default)]
pub struct EntityIndex {
    pub entity_id: Option<String>,
    pub pk_id: Option<String>,
    pub field_ids: HashSet<String>,
    pub field_keys: HashSet<String>,
    pub entry_ids: HashSet<String>,
    pub operation_ids: HashSet<String>,
    pub operation_keys: HashSet<String>,
    pub rule_ids: HashSet<String>,
}

impl EntityIndex {
    /// 合并页面规则标识（扩展元素 FormRule 关系解析用）。
    pub fn extend_rules(&mut self, ids: impl IntoIterator<Item = String>) {
        self.rule_ids.extend(ids);
    }
}

/// 查找实体根下的主实体节点（Items 首个子实体）。
pub fn main_entity_node<'a, 'input>(root: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
    let items = child(root, "Items")?;
    kids(items).find(|n| MAIN_ENTITY_TAGS.contains(&n.tag_name().name()))
}

/// 实体根标签判定。
pub fn is_entity_root(tag: &str) -> bool {
    tag == "EntityMetadata"
}

/// 同标签单子节点表示的一层包裹（扩展实体常见），向内解包。
fn unwrap_same<'a, 'input>(node: Node<'a, 'input>) -> Node<'a, 'input> {
    let mut current = node;
    loop {
        let children: Vec<Node> = kids(current).collect();
        if children.len() == 1 && children[0].tag_name().name() == current.tag_name().name() {
            current = children[0];
        } else {
            return current;
        }
    }
}

fn main_child<'a, 'input>(main: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    main.children()
        .find(|c| c.tag_name().name() == name)
        .map(unwrap_same)
}

/// 转换实体根，产出业务对象与索引。
pub fn convert_entity(root: Node<'_, '_>) -> Option<EntityOutput> {
    let main = main_entity_node(root)?;
    let mut index = EntityIndex {
        entity_id: text(main, "Id"),
        ..Default::default()
    };
    let items = child(root, "Items")?;

    let entities: Vec<Node> = kids(items)
        .filter(|n| n.tag_name().name() == "EntryEntity")
        .collect();
    let entry_ids: HashSet<String> = entities.iter().filter_map(|n| text(*n, "Id")).collect();
    index.entry_ids.extend(entry_ids.iter().cloned());

    let mut header_fields = Vec::new();
    let mut entry_field_nodes: Vec<(String, Node)> = Vec::new();
    for node in kids(items) {
        if !is_field_tag(node.tag_name().name()) {
            continue;
        }
        match text(node, "ParentId") {
            Some(parent) if entry_ids.contains(&parent) => {
                entry_field_nodes.push((parent, node));
            }
            _ => header_fields.push(node),
        }
    }

    let fields: Vec<Value> = header_fields
        .iter()
        .map(|node| {
            if let Some(id) = text(*node, "Id") {
                index.field_ids.insert(id);
            }
            if let Some(key) = text(*node, "Key") {
                index.field_keys.insert(key);
            }
            convert_field(*node)
        })
        .collect();

    let mut field_relations = Vec::new();
    for node in &header_fields {
        if let Some(id) = text(*node, "Id") {
            field_relations.push((id, field_relations_of(*node)));
        }
    }

    let mut entries = Vec::new();
    for entry in &entities {
        let mut map = Map::new();
        put_str(&mut map, "id", text(*entry, "Id"));
        put_str(&mut map, "key", text(*entry, "Key"));
        put_str(&mut map, "name", text(*entry, "Name"));
        map.insert(
            "kind".into(),
            Value::String(entry.tag_name().name().to_string()),
        );
        if let Some(table) = text(*entry, "TableName") {
            let mut storage = Map::new();
            storage.insert("tableName".into(), Value::String(table));
            put_object(&mut map, "storage", storage);
        }
        if let Some(entry_index) = text(*entry, "Index").and_then(|v| int_text(&v)) {
            put_int(&mut map, "index", Some(entry_index));
        }
        let props = entry_props(*entry);
        put_object(&mut map, "props", props);

        let entry_id = text(*entry, "Id");
        let entry_fields: Vec<Value> = entry_field_nodes
            .iter()
            .filter(|(parent, _)| Some(parent.as_str()) == entry_id.as_deref())
            .map(|(_, node)| {
                if let Some(id) = text(*node, "Id") {
                    index.field_ids.insert(id);
                }
                if let Some(key) = text(*node, "Key") {
                    index.field_keys.insert(key);
                }
                convert_field(*node)
            })
            .collect();
        put_array_always(&mut map, "fields", entry_fields);
        for (parent, node) in &entry_field_nodes {
            if Some(parent.as_str()) != entry_id.as_deref() {
                continue;
            }
            if let Some(id) = text(*node, "Id") {
                field_relations.push((id, field_relations_of(*node)));
            }
        }

        let rules = match rules_container(*entry) {
            Some(container) => {
                let rules = convert_rules(container);
                collect_rule_ids(&rules, &mut index);
                rules
            }
            None => Vec::new(),
        };
        put_array_always(&mut map, "rules", rules);
        entries.push(obj(map));
    }

    let operations = match main_child(main, "Operations") {
        Some(container) => kids(container)
            .filter(|n| n.tag_name().name() == "Operation")
            .map(|op| {
                if let Some(id) = text(op, "Id") {
                    index.operation_ids.insert(id);
                }
                if let Some(key) = text(op, "Key") {
                    index.operation_keys.insert(key);
                }
                convert_operation(op)
            })
            .collect(),
        None => Vec::new(),
    };

    let rules = match rules_container(main) {
        Some(container) => {
            let rules = convert_rules(container);
            collect_rule_ids(&rules, &mut index);
            rules
        }
        None => Vec::new(),
    };

    let mut bo = Map::new();
    put_str(&mut bo, "id", text(main, "Id"));
    put_str(&mut bo, "key", text(main, "Key"));
    put_str(&mut bo, "name", text(main, "Name"));
    bo.insert(
        "kind".into(),
        Value::String(main.tag_name().name().to_string()),
    );
    bo.insert("level".into(), Value::Number(0.into()));
    bo.insert("identity".into(), convert_identity(root));
    bo.insert("storage".into(), convert_storage(main));
    bo.insert("capabilities".into(), convert_capabilities(main));
    bo.insert("permissions".into(), convert_permissions(main));
    put_array_always(&mut bo, "fields", fields);
    put_array_always(&mut bo, "entries", entries);
    put_array_always(&mut bo, "operations", operations);
    put_array_always(&mut bo, "rules", rules);

    index.pk_id = text(main, "PkId");
    let extensions = convert_extensions(root);

    Some(EntityOutput {
        value: obj(bo),
        index,
        extensions,
        field_relations,
    })
}

fn collect_rule_ids(rules: &[Value], index: &mut EntityIndex) {
    for rule in rules {
        if let Some(id) = rule.get("id").and_then(Value::as_str) {
            index.rule_ids.insert(id.to_string());
        }
    }
}

fn convert_identity(root: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "modeType", text(root, "ModelType"));
    put_str(&mut map, "inheritPath", text(root, "InheritPath"));
    put_str(&mut map, "devType", text(root, "DevType"));
    if let Some(isv) = child(root, "Isv") {
        map.insert(
            "isv".into(),
            Value::String(node_text(isv).unwrap_or_default()),
        );
    }
    put_str(&mut map, "parentId", text(root, "ParentId"));
    put_str(&mut map, "masterId", text(root, "MasterId"));
    put_str(&mut map, "bizAppId", text(root, "BizappId"));
    put_true(
        &mut map,
        "enableGlobalExtLimits",
        text(root, "EnableGlobalExtLimits").and_then(|v| bool_text(&v)),
    );
    obj(map)
}

fn convert_storage(main: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "tableName", text(main, "TableName"));
    put_str(&mut map, "dbRoute", text(main, "dbRoute"));
    put_str(&mut map, "pkId", text(main, "PkId"));
    put_str(&mut map, "pkField", text(main, "PkFieldName"));
    obj(map)
}

fn entry_props(entry: Node<'_, '_>) -> JsonMap {
    let mut props = Map::new();
    put_str(&mut props, "defaultRows", text(entry, "DefaultRows"));
    put_str(&mut props, "keyFieldId", text(entry, "KeyFieldId"));
    put_true(
        &mut props,
        "quickAdd",
        text(entry, "QuickAdd").and_then(|v| bool_text(&v)),
    );
    put_true(
        &mut props,
        "entryMustInput",
        text(entry, "EntryMustInput").and_then(|v| bool_text(&v)),
    );
    put_str(&mut props, "fieldName", text(entry, "FieldName"));
    put_str(
        &mut props,
        "entryPkFieldName",
        text(entry, "EntryPkFieldName"),
    );
    props
}

fn convert_capabilities(main: Node<'_, '_>) -> Value {
    let mut map = Map::new();

    if let Some(node) = main_child(main, "BusinessControl") {
        let mut control = Map::new();
        for (tag, key) in [
            ("Voucher", "voucher"),
            ("BillType", "billType"),
            ("BOTP", "botp"),
            ("IsPrint", "isPrint"),
            ("CodeNumber", "codeNumber"),
            ("WorkFlow", "workFlow"),
        ] {
            put_true(
                &mut control,
                key,
                text(node, tag).and_then(|v| bool_text(&v)),
            );
        }
        if !control.is_empty() {
            map.insert("businessControl".into(), obj(control));
        }
    }

    if let Some(node) = main_child(main, "NetworkControl") {
        let list: Vec<Value> = kids(node)
            .filter(|n| n.tag_name().name() == "NetCtrlOperation")
            .map(|item| {
                let mut op = Map::new();
                put_str(&mut op, "operationKey", text(item, "OperationKey"));
                put_str(&mut op, "groupId", text(item, "GroupId"));
                put_str(&mut op, "id", text(item, "Id"));
                put_str(&mut op, "key", text(item, "Key"));
                obj(op)
            })
            .collect();
        put_array(&mut map, "networkControl", list);
    }

    if let Some(node) = main_child(main, "LinkSet") {
        let mut link = Map::new();
        put_str(&mut link, "trackerTable", text(node, "TrackerTable"));
        put_str(
            &mut link,
            "writeBackSnapshotTable",
            text(node, "WbSnapTable"),
        );
        if let Some(items) = node.children().find(|c| c.tag_name().name() == "Items") {
            let list: Vec<Value> = kids(items)
                .filter(|n| n.tag_name().name() == "LinkSetItem")
                .map(|item| {
                    let mut entry = Map::new();
                    put_str(&mut entry, "linkEntityKey", text(item, "LinkEntityKey"));
                    put_str(&mut entry, "parentEntityId", text(item, "ParentEntityId"));
                    put_str(&mut entry, "tableName", text(item, "TableName"));
                    obj(entry)
                })
                .collect();
            put_array(&mut link, "items", list);
        }
        let plugins = super::plugins::link_set_plugins(node);
        if !plugins.is_empty() {
            put_array(&mut link, "plugins", plugins);
        }
        if !link.is_empty() {
            map.insert("linkSet".into(), obj(link));
        }
    }

    if let Some(node) = main_child(main, "CtLinkSet") {
        let mut ct = Map::new();
        put_str(&mut ct, "trackerTable", text(node, "CtTrackerTable"));
        put_str(
            &mut ct,
            "writeBackSnapshotTable",
            text(node, "CtWbSnapTable"),
        );
        if !ct.is_empty() {
            map.insert("ctLinkSet".into(), obj(ct));
        }
    }

    if let Some(node) = main_child(main, "SplitTables") {
        let list: Vec<Value> = kids(node)
            .filter(|n| n.tag_name().name() == "SplitTable")
            .map(|item| {
                let mut table = Map::new();
                put_str(&mut table, "id", text(item, "Id"));
                put_str(&mut table, "suffix", text(item, "Suffix"));
                put_str(&mut table, "description", text(item, "Description"));
                obj(table)
            })
            .collect();
        if !list.is_empty() {
            put_array(&mut map, "splitTables", list);
        }
    }

    if let Some(field_id) = main_child(main, "BillStatus").and_then(node_text) {
        put_str(&mut map, "billStatusFieldId", Some(field_id));
    }
    if let Some(value) = main_child(main, "BillParameter").and_then(node_text) {
        put_str(&mut map, "billParameterTemplate", Some(value));
    }
    if let Some(value) = main_child(main, "UserOption").and_then(node_text) {
        put_str(&mut map, "userOptionTemplate", Some(value));
    }
    if let Some(value) = main_child(main, "NumberFieldId").and_then(node_text) {
        put_str(&mut map, "numberFieldId", Some(value));
    }
    if let Some(value) = main_child(main, "NameFieldId").and_then(node_text) {
        put_str(&mut map, "nameFieldId", Some(value));
    }
    if let Some(value) = main_child(main, "ForbidStatusName").and_then(node_text) {
        put_str(&mut map, "forbidStatusName", Some(value));
    }
    if let Some(value) = main_child(main, "MainOrg").and_then(node_text) {
        put_str(&mut map, "mainOrg", Some(value));
    }
    if let Some(raw) = main_child(main, "DefaultPageSetting").and_then(node_text) {
        map.insert(
            "defaultPageSetting".into(),
            json_text(&raw).unwrap_or(Value::String(raw)),
        );
    }
    put_true(
        &mut map,
        "enableExtendProperty",
        main_child(main, "EnableExtendProperty")
            .and_then(node_text)
            .and_then(|v| bool_text(&v)),
    );
    put_true(
        &mut map,
        "enableInheritProperty",
        main_child(main, "EnableInheritProperty")
            .and_then(node_text)
            .and_then(|v| bool_text(&v)),
    );
    obj(map)
}

fn convert_permissions(main: Node<'_, '_>) -> Value {
    let mut map = Map::new();

    if let Some(node) = main_child(main, "PermissionControl") {
        put_true(
            &mut map,
            "controlFunction",
            text(node, "ControlFunction").and_then(|v| bool_text(&v)),
        );
    }

    if let Some(node) = main_child(main, "PermissionDimension") {
        let mut dimension = Map::new();
        put_str(
            &mut dimension,
            "dimensionControl",
            text(node, "DimensionControl"),
        );
        put_str(&mut dimension, "dataDimension", text(node, "DataDimension"));
        put_str(
            &mut dimension,
            "dataDimensionField",
            text(node, "DataDimensionField"),
        );
        let publish_apps = text(node, "PublishApps")
            .and_then(|raw| json_text(&raw))
            .and_then(|value| match value {
                Value::Array(list) => Some(list),
                _ => None,
            })
            .unwrap_or_default();
        put_array_always(&mut dimension, "publishApps", publish_apps);
        put_str(&mut dimension, "id", text(node, "Id"));
        put_str(&mut dimension, "key", text(node, "Key"));
        put_str(&mut dimension, "name", text(node, "Name"));
        if !dimension.is_empty() {
            map.insert("dimension".into(), obj(dimension));
        }
    }

    if let Some(node) = main_child(main, "PermissionItems") {
        let list: Vec<Value> = kids(node)
            .filter(|n| n.tag_name().name() == "PermissionItem")
            .map(|item| {
                let mut entry = Map::new();
                put_str(&mut entry, "itemId", text(item, "ItemId"));
                put_int(
                    &mut entry,
                    "index",
                    text(item, "Index").and_then(|v| int_text(&v)),
                );
                obj(entry)
            })
            .collect();
        if !list.is_empty() {
            put_array(&mut map, "items", list);
        }
    }

    obj(map)
}

fn convert_operation(op: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "id", text(op, "Id"));
    put_str(&mut map, "key", text(op, "Key"));
    put_str(&mut map, "name", text(op, "Name"));
    map.insert("kind".into(), Value::String("Operation".into()));
    put_str(&mut map, "operationType", text(op, "OperationType"));
    put_bool(
        &mut map,
        "logEnabled",
        text(op, "LogEnable").and_then(|v| bool_text(&v)),
    );
    put_bool(
        &mut map,
        "messageEnabled",
        text(op, "OpMessageEnable").and_then(|v| bool_text(&v)),
    );
    if let Some(value) = text(op, "ConfirmMsg") {
        map.insert("confirmMessage".into(), Value::String(value));
    }
    if let Some(value) = text(op, "SuccessMsg") {
        map.insert("successMessage".into(), Value::String(value));
    }
    if let Some(node) = op
        .children()
        .find(|c| c.tag_name().name() == "PermissionItem")
    {
        let node = unwrap_same(node);
        let mut item = Map::new();
        put_str(&mut item, "itemId", text(node, "ItemId"));
        put_int(
            &mut item,
            "index",
            text(node, "Index").and_then(|v| int_text(&v)),
        );
        if !item.is_empty() {
            put_object(&mut map, "permissionItem", item);
        }
    }
    if let Some(node) = op
        .children()
        .find(|c| c.tag_name().name() == "RefreshFields")
    {
        let ids: Vec<Value> = kids(node)
            .filter(|n| n.tag_name().name() == "FieldId")
            .filter_map(|n| n.children().find(|c| c.tag_name().name() == "Id"))
            .filter_map(node_text)
            .map(Value::String)
            .collect();
        if !ids.is_empty() {
            put_array(&mut map, "refreshFieldIds", ids);
        }
    }
    let parameters = match op.children().find(|c| c.tag_name().name() == "Parameter") {
        Some(container) => kids(container)
            .map(|param| {
                let mut entry = Map::new();
                entry.insert(
                    "kind".into(),
                    Value::String(param.tag_name().name().to_string()),
                );
                let props = scalar_props(param, &["Plugins"], &[]);
                put_object(&mut entry, "props", props);
                obj(entry)
            })
            .collect(),
        None => Vec::new(),
    };
    put_array_always(&mut map, "parameters", parameters);

    let validations = match op.children().find(|c| c.tag_name().name() == "Validations") {
        Some(container) => kids(container).map(convert_validation).collect(),
        None => Vec::new(),
    };
    put_array_always(&mut map, "validations", validations);

    let biz_rules = match op.children().find(|c| c.tag_name().name() == "OpBizRules") {
        Some(container) => kids(container)
            .filter(|n| n.tag_name().name() == "OpBizRuleElement")
            .map(convert_op_biz_rule)
            .collect(),
        None => Vec::new(),
    };
    put_array_always(&mut map, "bizRules", biz_rules);

    put_array_always(&mut map, "plugins", operation_plugins(op));
    obj(map)
}

fn convert_validation(node: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "id", text(node, "Id"));
    map.insert(
        "kind".into(),
        Value::String(node.tag_name().name().to_string()),
    );
    put_str(&mut map, "ruleType", text(node, "RuleType"));
    put_bool(
        &mut map,
        "enabled",
        text(node, "Enabled").and_then(|v| bool_text(&v)),
    );
    if let Some(value) = text(node, "Description") {
        map.insert("description".into(), Value::String(value));
    }
    if let Some(value) = text(node, "Message") {
        map.insert("message".into(), Value::String(value));
    }
    if let Some(value) = text(node, "Expression") {
        map.insert("expression".into(), Value::String(value));
    }
    if let Some(value) = text(node, "Keyword") {
        map.insert("keyword".into(), Value::String(value));
    }
    put_true(
        &mut map,
        "trueThrow",
        text(node, "TrueThrow").and_then(|v| bool_text(&v)),
    );
    if let Some(value) = text(node, "CustomPromp") {
        map.insert("customPrompt".into(), Value::String(value));
    }
    put_true(
        &mut map,
        "checkEmptyValue",
        text(node, "IsCheckEmptyValue").and_then(|v| bool_text(&v)),
    );
    if let Some(value) = text(node, "RunClass") {
        map.insert("runClass".into(), Value::String(value));
    }
    if let Some(node) = node
        .children()
        .find(|c| c.tag_name().name() == "PreCondition")
    {
        let node = unwrap_same(node);
        let mut pre = Map::new();
        put_str(&mut pre, "expression", text(node, "RuleCondition"));
        put_str(&mut pre, "description", text(node, "RuleDescription"));
        put_str(&mut pre, "id", text(node, "Id"));
        if !pre.is_empty() {
            put_object(&mut map, "preCondition", pre);
        }
    }
    if let Some(node) = node.children().find(|c| c.tag_name().name() == "Fields") {
        let ids: Vec<Value> = kids(node)
            .filter(|n| n.tag_name().name() == "FieldId")
            .filter_map(|n| n.children().find(|c| c.tag_name().name() == "Id"))
            .filter_map(node_text)
            .map(Value::String)
            .collect();
        if !ids.is_empty() {
            put_array(&mut map, "fieldIds", ids);
        }
    }
    obj(map)
}

fn convert_op_biz_rule(node: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    put_str(&mut map, "id", text(node, "Id"));
    put_str(&mut map, "name", text(node, "Name"));
    put_str(&mut map, "key", text(node, "Key"));
    put_str(&mut map, "ruleType", text(node, "RuleType"));
    if let Some(value) = text(node, "PreconditionDesc") {
        map.insert("preconditionDescription".into(), Value::String(value));
    }
    if let Some(raw) = text(node, "Parameter") {
        map.insert(
            "parameter".into(),
            json_text(&raw).unwrap_or(Value::String(raw)),
        );
    }
    put_bool(
        &mut map,
        "enabled",
        text(node, "Enable").and_then(|v| bool_text(&v)),
    );
    obj(map)
}

fn convert_extensions(root: Node<'_, '_>) -> Vec<Value> {
    let Some(container) = root
        .children()
        .find(|c| c.tag_name().name() == "ExtElements")
    else {
        return Vec::new();
    };
    kids(container)
        .filter(|n| n.tag_name().name() == "ExtElement")
        .map(|group| {
            let mut map = Map::new();
            put_str(&mut map, "type", text(group, "Type"));
            let items = match group.children().find(|c| c.tag_name().name() == "Items") {
                Some(items) => kids(items)
                    .filter(|n| n.tag_name().name() == "Item")
                    .map(|item| {
                        let mut entry = Map::new();
                        put_str(&mut entry, "id", text(item, "Id"));
                        let props: Vec<Value> =
                            match item.children().find(|c| c.tag_name().name() == "Props") {
                                Some(props) => kids(props)
                                    .filter(|n| n.tag_name().name() == "Prop")
                                    .map(|prop| {
                                        let mut property = Map::new();
                                        put_str(&mut property, "id", text(prop, "Id"));
                                        put_str(&mut property, "lockType", text(prop, "LockType"));
                                        obj(property)
                                    })
                                    .collect(),
                                None => Vec::new(),
                            };
                        put_array(&mut entry, "props", props);
                        obj(entry)
                    })
                    .collect(),
                None => Vec::new(),
            };
            put_array(&mut map, "items", items);
            obj(map)
        })
        .collect()
}
