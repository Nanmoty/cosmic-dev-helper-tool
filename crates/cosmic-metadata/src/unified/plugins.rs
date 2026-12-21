//! 插件节点统一转换。

use std::collections::HashSet;

use roxmltree::Node;
use serde_json::{Map, Value};

use super::util::{bool_text, camel, int_text, kids, node_text, text};

/// 插件容器标签与 (kind, container) 映射。
fn container_kind(container: &str) -> Option<(&'static str, &'static str)> {
    match container {
        "Plugins" => Some(("server", "Plugins")),
        "JsPlugins" => Some(("js", "JsPlugins")),
        "PlugIns" => Some(("server", "PlugIns")),
        "ReportQueryPlugin" => Some(("reportQuery", "ReportQueryPlugin")),
        "ReportPlugin" => Some(("report", "ReportPlugin")),
        _ => None,
    }
}

/// 转换单个 `<Plugin>` 元素。
pub fn convert_plugin_node(node: Node<'_, '_>, kind: &str, container: &str) -> Value {
    let mut map = Map::new();
    let class_name = text(node, "ClassName")
        .or_else(|| node_text(node))
        .unwrap_or_default();
    map.insert("className".into(), Value::String(class_name));
    map.insert("kind".into(), Value::String(kind.to_string()));
    map.insert("container".into(), Value::String(container.to_string()));
    let enabled = text(node, "Enabled")
        .and_then(|v| bool_text(&v))
        .unwrap_or(true);
    map.insert("enabled".into(), Value::Bool(enabled));
    if let Some(description) = text(node, "Description") {
        map.insert("description".into(), Value::String(description));
    }
    let order = text(node, "RowKey")
        .or_else(|| text(node, "Order"))
        .or_else(|| text(node, "Seq"))
        .and_then(|v| int_text(&v));
    if let Some(order) = order {
        map.insert("order".into(), Value::Number(order.into()));
    }
    for (tag, key) in [
        ("FPK", "fpk"),
        ("BizAppId", "bizAppId"),
        ("Type", "type"),
        ("SourceNumber", "sourceNumber"),
        ("SourceName", "sourceName"),
        ("ScriptNumber", "scriptNumber"),
    ] {
        if let Some(value) = text(node, tag) {
            map.insert(key.into(), Value::String(value));
        }
    }
    Value::Object(map)
}

/// 转换插件容器（Plugins/JsPlugins/PlugIns/ReportQueryPlugin/ReportPlugin）。
///
/// 同一容器内不按类名去重；跨容器由调用方通过 [`dedupe_plugins`] 处理。
pub fn convert_plugin_container(node: Node<'_, '_>) -> Vec<Value> {
    let container = node.tag_name().name();
    let Some((kind, container_name)) = container_kind(container) else {
        return Vec::new();
    };
    if container == "ReportPlugin" {
        let Some(class_name) = node_text(node) else {
            return Vec::new();
        };
        let mut map = Map::new();
        map.insert("className".into(), Value::String(class_name));
        map.insert("kind".into(), Value::String(kind.to_string()));
        map.insert("container".into(), Value::String(container.to_string()));
        map.insert("enabled".into(), Value::Bool(true));
        return vec![Value::Object(map)];
    }
    kids(node)
        .filter(|c| c.tag_name().name() == "Plugin")
        .map(|plugin| convert_plugin_node(plugin, kind, container_name))
        .collect()
}

/// 收集节点下指定名字的插件容器（含 ReportPlugin 裸文本节点）。
pub fn collect_plugins(node: Node<'_, '_>, names: &[&str]) -> Vec<Value> {
    let mut plugins = Vec::new();
    for key in kids(node) {
        let tag = key.tag_name().name();
        if names.contains(&tag) {
            plugins.extend(convert_plugin_container(key));
        }
    }
    dedupe_plugins(plugins)
}

/// 按类名去重：reportQuery/report 容器优先于其他容器保留。
pub fn dedupe_plugins(plugins: Vec<Value>) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut report_query: HashSet<String> = HashSet::new();
    for plugin in &plugins {
        let kind = plugin.get("kind").and_then(Value::as_str).unwrap_or("");
        if (kind == "reportQuery" || kind == "report")
            && let Some(class_name) = plugin.get("className").and_then(Value::as_str)
        {
            report_query.insert(class_name.to_string());
        }
    }
    let mut result = Vec::with_capacity(plugins.len());
    for plugin in plugins {
        let class_name = plugin
            .get("className")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let kind = plugin.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "report" && report_query.contains(&class_name) && !seen.contains(&class_name) {
            continue;
        }
        if !seen.insert(class_name) {
            continue;
        }
        result.push(plugin);
    }
    result
}

/// 控件插件：Plugins/JsPlugins/ReportQueryPlugin/ReportPlugin。
pub fn control_plugins(node: Node<'_, '_>) -> Vec<Value> {
    collect_plugins(
        node,
        &["Plugins", "JsPlugins", "ReportQueryPlugin", "ReportPlugin"],
    )
}

/// 操作插件：Plugins/JsPlugins。
pub fn operation_plugins(node: Node<'_, '_>) -> Vec<Value> {
    collect_plugins(node, &["Plugins", "JsPlugins"])
}

/// 关联配置插件：PlugIns。
pub fn link_set_plugins(node: Node<'_, '_>) -> Vec<Value> {
    collect_plugins(node, &["PlugIns"])
}

/// 供其他模块使用的容器映射。
pub fn kind_for_container(container: &str) -> Option<&'static str> {
    container_kind(container).map(|(kind, _)| kind)
}

/// 判定控件子节点是否为插件容器。
pub fn is_plugin_container(tag: &str) -> bool {
    container_kind(tag).is_some()
}

/// camel 辅助（参数结构化 props 使用）。
pub fn camel_key(tag: &str) -> String {
    camel(tag)
}
