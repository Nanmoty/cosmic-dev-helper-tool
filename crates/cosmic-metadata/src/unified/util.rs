//! 统一元数据 JSON 的通用节点与值工具。

use roxmltree::Node;
use serde_json::{Map, Value};

/// JSON 对象。
pub type JsonMap = Map<String, Value>;

/// 遍历元素子节点。
pub fn kids<'a, 'input>(node: Node<'a, 'input>) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(|c| c.is_element())
}

/// 查找第一个同名元素子节点。
pub fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

/// 查找第一个命中候选标签的元素子节点。
pub fn child_any<'a, 'input>(node: Node<'a, 'input>, names: &[&str]) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|c| c.is_element() && names.contains(&c.tag_name().name()))
}

/// 节点文本（去除首尾空白，空串视为不存在）。
pub fn node_text(node: Node<'_, '_>) -> Option<String> {
    let text = node.text()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// 子节点文本。
pub fn text(node: Node<'_, '_>, name: &str) -> Option<String> {
    child(node, name).and_then(node_text)
}

/// 节点属性值（空串视为不存在）。
pub fn attr(node: Node<'_, '_>, name: &str) -> Option<String> {
    node.attribute(name)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// 首字母小写的驼峰命名。
pub fn camel(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// 解析 XML 布尔文本。
pub fn bool_text(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// 解析整数文本。
pub fn int_text(value: &str) -> Option<i64> {
    value.parse().ok()
}

/// 尝试把文本解析为 JSON（对象/数组/标量均可）。
pub fn json_text(value: &str) -> Option<Value> {
    serde_json::from_str(value).ok()
}

/// 插入字符串（空值跳过）。
pub fn put_str(map: &mut JsonMap, key: &str, value: Option<String>) {
    if let Some(value) = value {
        map.insert(key.to_string(), Value::String(value));
    }
}

/// 仅当布尔为 true 时插入。
pub fn put_true(map: &mut JsonMap, key: &str, value: Option<bool>) {
    if value == Some(true) {
        map.insert(key.to_string(), Value::Bool(true));
    }
}

/// 插入整数。
pub fn put_int(map: &mut JsonMap, key: &str, value: Option<i64>) {
    if let Some(value) = value {
        map.insert(key.to_string(), Value::Number(value.into()));
    }
}

/// 布尔值条件插入（false 也保留）。
pub fn put_bool(map: &mut JsonMap, key: &str, value: Option<bool>) {
    if let Some(value) = value {
        map.insert(key.to_string(), Value::Bool(value));
    }
}

/// 数字属性的键白名单：这些键存在数字文本时按整数输出，否则按字符串。
pub const INT_PROPS: &[&str] = &[
    "maxAtmSize",
    "pageRow",
    "basedataEditStyle",
    "editStyle",
    "flexType",
    "masterIdType",
    "regionType",
    "showStyle",
    "timeZoneTransType",
];

/// 通用标量属性收集：标签转 camelCase；空值跳过；"false" 跳过；
/// "true" 输出布尔 true；白名单数字输出整数；其余输出字符串。
pub fn scalar_props(node: Node<'_, '_>, skip: &[&str], int_keys: &[&str]) -> JsonMap {
    let mut map = JsonMap::new();
    for item in kids(node) {
        let name = item.tag_name().name();
        if skip.contains(&name) || item.children().any(|c| c.is_element()) {
            continue;
        }
        let Some(text) = node_text(item) else {
            continue;
        };
        let key = camel(name);
        if text == "false" {
            continue;
        }
        if text == "true" {
            map.insert(key, Value::Bool(true));
            continue;
        }
        if int_keys.contains(&key.as_str())
            && let Some(number) = int_text(&text)
        {
            map.insert(key, Value::Number(number.into()));
            continue;
        }
        map.insert(key, Value::String(text));
    }
    map
}

/// 对象值转为 Value 并仅在非空时插入。
pub fn put_object(map: &mut JsonMap, key: &str, value: JsonMap) {
    if !value.is_empty() {
        map.insert(key.to_string(), Value::Object(value));
    }
}

/// 数组值仅在非空时插入。
pub fn put_array(map: &mut JsonMap, key: &str, value: Vec<Value>) {
    if !value.is_empty() {
        map.insert(key.to_string(), Value::Array(value));
    }
}

/// 顺序插入数组（空数组也保留）。
pub fn put_array_always(map: &mut JsonMap, key: &str, value: Vec<Value>) {
    map.insert(key.to_string(), Value::Array(value));
}

/// 构造 JSON 对象值。
pub fn obj(map: JsonMap) -> Value {
    Value::Object(map)
}
