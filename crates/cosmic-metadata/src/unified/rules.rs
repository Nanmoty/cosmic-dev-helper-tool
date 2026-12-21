//! 表单规则、业务规则与动作的统一转换。

use roxmltree::Node;
use serde_json::{Map, Value};

use super::util::{bool_text, child, int_text, json_text, kids, node_text, text};

const RULE_TAGS: &[&str] = &["FormRule", "BizRule", "ClientRule"];

/// 查找规则容器（Rules 或 ClientRules）。
pub fn rules_container<'a, 'input>(node: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|c| matches!(c.tag_name().name(), "Rules" | "ClientRules"))
}

/// 转换规则容器（Rules 或 ClientRules）下的全部规则。
pub fn convert_rules(container: Node<'_, '_>) -> Vec<Value> {
    kids(container)
        .filter(|c| RULE_TAGS.contains(&c.tag_name().name()))
        .map(convert_rule)
        .collect()
}

/// 转换单条规则。
pub fn convert_rule(node: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    if let Some(id) = text(node, "Id") {
        map.insert("id".into(), Value::String(id));
    }
    map.insert(
        "kind".into(),
        Value::String(node.tag_name().name().to_string()),
    );
    let enabled = text(node, "Enabled")
        .and_then(|v| bool_text(&v))
        .unwrap_or(true);
    map.insert("enabled".into(), Value::Bool(enabled));
    if let Some(description) = text(node, "Description") {
        map.insert("description".into(), Value::String(description));
    }
    if let Some(pre_description) = text(node, "PreDescription") {
        map.insert("preDescription".into(), Value::String(pre_description));
    }
    if let Some(rule_type) = text(node, "RuleType") {
        map.insert("ruleType".into(), Value::String(rule_type));
    }
    if let Some(pre_condition) = child(node, "PreCondition").and_then(node_text) {
        map.insert("preCondition".into(), Value::String(pre_condition));
    }
    if let Some(trigger_field) = text(node, "TriggerField") {
        map.insert("triggerField".into(), Value::String(trigger_field));
    }
    if let Some(seq) = text(node, "Seq").and_then(|v| int_text(&v)) {
        map.insert("seq".into(), Value::Number(seq.into()));
    }
    if let Some(actions) = child(node, "TrueActions") {
        map.insert("trueActions".into(), Value::Array(convert_actions(actions)));
    }
    if let Some(actions) = child(node, "FalseActions") {
        map.insert(
            "falseActions".into(),
            Value::Array(convert_actions(actions)),
        );
    }
    Value::Object(map)
}

/// 转换动作容器（TrueActions/FalseActions）下的全部动作。
pub fn convert_actions(container: Node<'_, '_>) -> Vec<Value> {
    kids(container).map(convert_action).collect()
}

/// 转换单个动作（标签即动作类型）。
pub fn convert_action(node: Node<'_, '_>) -> Value {
    let mut map = Map::new();
    if let Some(id) = text(node, "Id") {
        map.insert("id".into(), Value::String(id));
    }
    map.insert(
        "kind".into(),
        Value::String(node.tag_name().name().to_string()),
    );
    if let Some(action_type) = text(node, "ActionType") {
        map.insert("actionType".into(), Value::String(action_type));
    }
    if let Some(ret) = text(node, "RET").and_then(|v| int_text(&v)) {
        map.insert("ret".into(), Value::Number(ret.into()));
    }
    if let Some(description) = text(node, "Description") {
        map.insert("description".into(), Value::String(description));
    }
    if let Some(fields) = child(node, "Fields") {
        let ids: Vec<Value> = kids(fields)
            .filter(|c| c.tag_name().name() == "FieldId")
            .filter_map(|field| text(field, "Id").or_else(|| node_text(field)))
            .map(Value::String)
            .collect();
        if !ids.is_empty() {
            map.insert("fieldIds".into(), Value::Array(ids));
        }
    }
    if let Some(expression) = child(node, "Expression") {
        map.insert("expression".into(), node_value(expression));
    }
    if let Some(field_name) = child(node, "FieldName") {
        map.insert("fieldName".into(), node_value(field_name));
    }
    if let Some(styles) = child(node, "DisplayStyles") {
        let list: Vec<Value> = kids(styles)
            .filter(|c| c.tag_name().name() == "DisplayStyle")
            .map(|style| {
                let mut map = Map::new();
                if let Some(id) = text(style, "Id") {
                    map.insert("id".into(), Value::String(id));
                }
                for (tag, key) in [
                    ("Degree", "degree"),
                    ("FontSize", "fontSize"),
                    ("ForeColor", "foreColor"),
                    ("BackgroundColor", "backgroundColor"),
                ] {
                    if let Some(value) = text(style, tag) {
                        if let Some(number) = int_text(&value) {
                            map.insert(key.into(), Value::Number(number.into()));
                        } else {
                            map.insert(key.into(), Value::String(value));
                        }
                    }
                }
                Value::Object(map)
            })
            .collect();
        if !list.is_empty() {
            map.insert("displayStyles".into(), Value::Array(list));
        }
    }
    Value::Object(map)
}

/// 文本节点：无元素子节点时输出文本，支持 JSON 文本解析；否则输出对象。
fn node_value(node: Node<'_, '_>) -> Value {
    if node.children().any(|c| c.is_element()) {
        let mut map = Map::new();
        for item in kids(node) {
            if item.children().any(|c| c.is_element()) {
                map.insert(item.tag_name().name().to_string(), node_value(item));
            } else if let Some(text) = node_text(item) {
                if let Some(json) = json_text(&text) {
                    map.insert(item.tag_name().name().to_string(), json);
                } else {
                    map.insert(item.tag_name().name().to_string(), Value::String(text));
                }
            }
        }
        Value::Object(map)
    } else if let Some(text) = node_text(node) {
        if let Some(json) = json_text(&text) {
            json
        } else {
            Value::String(text)
        }
    } else {
        Value::Null
    }
}
