//! 字段节点转换：公共信封 + 引用 + 选项/状态/能力/过滤 + props。

use roxmltree::Node;
use serde_json::{Map, Value};

use super::util::{
    INT_PROPS, bool_text, child, int_text, json_text, kids, node_text, put_int, put_object,
    put_str, scalar_props, text,
};

/// 字段标签到语义类型映射（按标签分类映射）。
pub fn data_type(kind: &str) -> &'static str {
    match kind {
        "AccountField" => "account",
        "AmountField" => "amount",
        "AssistantField" => "assistant",
        "BasedataField" => "basedata",
        "BasedataPropField" => "basedataProperty",
        "BigIntField" => "long",
        "BillNoField" => "billNo",
        "BillStatusField" => "billStatus",
        "BillTypeField" => "billType",
        "BizUniqueCode" => "uniqueCode",
        "CheckBoxField" => "boolean",
        "ComboField" => "combo",
        "CreateDateField" => "dateTime",
        "CreaterField" => "user",
        "CurrencyField" => "currency",
        "CustomerField" => "customer",
        "DateField" => "date",
        "DateRangeField" => "dateRange",
        "DateTimeField" => "dateTime",
        "DecimalField" => "decimal",
        "ExchangeRateField" => "exchangeRate",
        "FlexField" => "flex",
        "IntegerField" => "integer",
        "ItemClassField" => "itemClass",
        "ItemClassTypeField" => "itemClassType",
        "LargeTextField" => "largeText",
        "MasterIdField" => "masterId",
        "MaterielField" => "material",
        "ModifierField" => "user",
        "ModifyDateField" => "dateTime",
        "MulBasedataField" => "multiBasedata",
        "MulComboField" => "multiCombo",
        "MuliLangTextField" => "multiLangText",
        "OrgField" => "org",
        "ProfitCenterField" => "profitCenter",
        "RefBillField" => "billRef",
        "SupplierField" => "supplier",
        "TextAreaField" => "textArea",
        "TextField" => "text",
        "UserField" => "user",
        _ => "unknown",
    }
}

/// 判定标签是否为字段节点。
pub fn is_field_tag(tag: &str) -> bool {
    tag.ends_with("Field") || tag == "BizUniqueCode"
}

const STRUCTURED_TAGS: &[&str] = &[
    "Features",
    "Items",
    "StatusItems",
    "Filter",
    "ItemTypes",
    "DefValueDesign",
];

const ENVELOPE_TAGS: &[&str] = &[
    "Id",
    "Key",
    "Name",
    "FieldName",
    "ParentId",
    "Index",
    "MustInput",
    "MustInputCondition",
    "DefValue",
    "MaxLength",
    "MinLength",
    "Precision",
    "Scale",
];

const REF_TAGS: &[&str] = &[
    "BaseEntityId",
    "BillEntityId",
    "RefBaseFieldId",
    "RefDisplayProp",
    "CurrencyFieldId",
    "OriginalCurrencyFieldId",
    "TargetCurrencyFieldId",
    "TypeFieldId",
    "OrgFieldId",
    "ExRateDateFieldId",
    "ExRateQuotationId",
    "ExRateTypeFieldId",
    "RefProps",
    "StartDateFieldKey",
    "EndDateFieldKey",
];

/// 转换单个字段节点。
pub fn convert_field(node: Node<'_, '_>) -> Value {
    let kind = node.tag_name().name();
    let mut map = Map::new();
    put_str(&mut map, "id", text(node, "Id"));
    put_str(&mut map, "key", text(node, "Key"));
    put_str(&mut map, "name", text(node, "Name"));
    map.insert("kind".into(), Value::String(kind.to_string()));
    map.insert(
        "dataType".into(),
        Value::String(data_type(kind).to_string()),
    );
    put_str(&mut map, "fieldName", text(node, "FieldName"));
    put_str(&mut map, "parentId", text(node, "ParentId"));
    if let Some(index) = text(node, "Index").and_then(|v| int_text(&v)) {
        put_int(&mut map, "index", Some(index));
    }
    let required = text(node, "MustInput")
        .and_then(|v| bool_text(&v))
        .unwrap_or(false);
    if required {
        map.insert("required".into(), Value::Bool(true));
    }
    if let Some(condition) = child(node, "MustInputCondition").and_then(node_text) {
        map.insert(
            "requiredCondition".into(),
            json_text(&condition).unwrap_or(Value::String(condition)),
        );
    }
    put_str(&mut map, "defaultValue", text(node, "DefValue"));
    if let Some(design) = convert_default_value_design(node) {
        map.insert("defaultValueExpression".into(), design);
    }
    put_int(
        &mut map,
        "maxLength",
        text(node, "MaxLength").and_then(|v| int_text(&v)),
    );
    put_int(
        &mut map,
        "minLength",
        text(node, "MinLength").and_then(|v| int_text(&v)),
    );
    put_int(
        &mut map,
        "precision",
        text(node, "Precision").and_then(|v| int_text(&v)),
    );
    put_int(
        &mut map,
        "scale",
        text(node, "Scale").and_then(|v| int_text(&v)),
    );
    let refs = convert_refs(node);
    put_object(&mut map, "ref", refs);
    let options = convert_options(node);
    if !options.is_empty() {
        map.insert("options".into(), Value::Array(options));
    }
    let status_items = convert_status_items(node);
    if !status_items.is_empty() {
        map.insert("statusItems".into(), Value::Array(status_items));
    }
    if let Some(features) = convert_features(node) {
        map.insert("features".into(), features);
    }
    if let Some(filter) = convert_filter(node) {
        map.insert("filter".into(), filter);
    }
    let mut skip: Vec<&str> = Vec::new();
    skip.extend_from_slice(ENVELOPE_TAGS);
    skip.extend_from_slice(STRUCTURED_TAGS);
    skip.extend_from_slice(REF_TAGS);
    let mut props = scalar_props(node, &skip, INT_PROPS);
    if let Some(item_types) = convert_item_types(node) {
        props.insert("itemTypes".into(), Value::Array(item_types));
    }
    put_object(&mut map, "props", props);
    Value::Object(map)
}

/// 字段关系条目：(关系类型, via, 目标标识)。
pub type FieldRelation = (&'static str, &'static str, String);

/// 字段引用关系（按统一结构的固定引用顺序）。
pub fn field_relations(node: Node<'_, '_>) -> Vec<FieldRelation> {
    let mut list = Vec::new();
    for (tag, rel_type, via) in [
        ("BaseEntityId", "fieldBaseData", "entityId"),
        ("BillEntityId", "fieldRefBill", "billEntityId"),
        ("RefBaseFieldId", "fieldRefField", "baseFieldId"),
        ("CurrencyFieldId", "fieldCurrency", "currencyFieldId"),
        (
            "OriginalCurrencyFieldId",
            "fieldCurrencyOriginal",
            "originalCurrencyFieldId",
        ),
        (
            "TargetCurrencyFieldId",
            "fieldCurrencyTarget",
            "targetCurrencyFieldId",
        ),
        ("TypeFieldId", "fieldType", "typeFieldId"),
        ("OrgFieldId", "fieldOrg", "orgFieldId"),
        (
            "ExRateDateFieldId",
            "fieldExchangeRate",
            "exchangeRateDateFieldId",
        ),
        (
            "ExRateQuotationId",
            "fieldExchangeRate",
            "exchangeRateQuotationId",
        ),
        (
            "ExRateTypeFieldId",
            "fieldExchangeRate",
            "exchangeRateTypeFieldId",
        ),
    ] {
        if let Some(value) = text(node, tag) {
            list.push((rel_type, via, value));
        }
    }
    list
}

fn convert_default_value_design(node: Node<'_, '_>) -> Option<Value> {
    let outer = child(node, "DefValueDesign")?;
    let design = child(outer, "DefValueDesign")?;
    let mut map = Map::new();
    if let Some(func_type) = text(design, "FuncType") {
        map.insert("funcType".into(), Value::String(func_type));
    }
    if let Some(param) = text(design, "FuncParameter") {
        map.insert(
            "funcParameter".into(),
            json_text(&param).unwrap_or(Value::String(param)),
        );
    }
    if map.is_empty() {
        None
    } else {
        Some(Value::Object(map))
    }
}

fn convert_refs(node: Node<'_, '_>) -> Map<String, Value> {
    let mut refs = Map::new();
    for (tag, key) in [
        ("BaseEntityId", "entityId"),
        ("BillEntityId", "billEntityId"),
        ("RefBaseFieldId", "baseFieldId"),
        ("RefDisplayProp", "displayProp"),
        ("CurrencyFieldId", "currencyFieldId"),
        ("OriginalCurrencyFieldId", "originalCurrencyFieldId"),
        ("TargetCurrencyFieldId", "targetCurrencyFieldId"),
        ("TypeFieldId", "typeFieldId"),
        ("OrgFieldId", "orgFieldId"),
        ("ExRateDateFieldId", "exchangeRateDateFieldId"),
        ("ExRateQuotationId", "exchangeRateQuotationId"),
        ("ExRateTypeFieldId", "exchangeRateTypeFieldId"),
        ("StartDateFieldKey", "startDateFieldKey"),
        ("EndDateFieldKey", "endDateFieldKey"),
    ] {
        if let Some(value) = text(node, tag) {
            refs.insert(key.to_string(), Value::String(value));
        }
    }
    if let Some(ref_props) = child(node, "RefProps") {
        let names: Vec<Value> = kids(ref_props)
            .filter(|c| c.tag_name().name() == "RefProp")
            .filter_map(|prop| text(prop, "Name"))
            .map(Value::String)
            .collect();
        if !names.is_empty() {
            refs.insert("refProps".into(), Value::Array(names));
        }
    }
    refs
}

fn convert_options(node: Node<'_, '_>) -> Vec<Value> {
    let Some(items) = child(node, "Items") else {
        return Vec::new();
    };
    kids(items)
        .filter(|c| c.tag_name().name() == "ComboItem")
        .map(|item| {
            let mut map = Map::new();
            put_str(&mut map, "caption", text(item, "Caption"));
            put_str(&mut map, "value", text(item, "Value"));
            put_int(
                &mut map,
                "seq",
                text(item, "Seq").and_then(|v| int_text(&v)),
            );
            Value::Object(map)
        })
        .collect()
}

fn convert_status_items(node: Node<'_, '_>) -> Vec<Value> {
    let Some(items) = child(node, "StatusItems") else {
        return Vec::new();
    };
    kids(items)
        .filter(|c| c.tag_name().name() == "StatusItem")
        .map(|item| {
            let mut map = Map::new();
            put_str(&mut map, "id", text(item, "Id"));
            put_str(&mut map, "statusKey", text(item, "statuskey"));
            put_str(&mut map, "statusName", text(item, "statusname"));
            put_str(&mut map, "operatorKey", text(item, "operationerkey"));
            put_str(&mut map, "operationDateKey", text(item, "operationdatekey"));
            if text(item, "clearoperationkey")
                .and_then(|v| bool_text(&v))
                .unwrap_or(false)
            {
                map.insert("clearOperationKey".into(), Value::Bool(true));
            }
            Value::Object(map)
        })
        .collect()
}

fn convert_features(node: Node<'_, '_>) -> Option<Value> {
    let outer = child(node, "Features")?;
    let inner = child(outer, "Features").unwrap_or(outer);
    let mut map = Map::new();
    for item in kids(inner) {
        let name = item.tag_name().name();
        if name == "Ver" {
            continue;
        }
        if let Some(value) = node_text(item).and_then(|v| bool_text(&v)) {
            map.insert(super::util::camel(name), Value::Bool(value));
        }
    }
    if map.is_empty() {
        None
    } else {
        Some(Value::Object(map))
    }
}

fn convert_filter(node: Node<'_, '_>) -> Option<Value> {
    let outer = child(node, "Filter")?;
    let condition = child(outer, "FilterCondition").unwrap_or(outer);
    let mut map = Map::new();
    put_str(&mut map, "description", text(condition, "Filter"));
    let mut rows = Vec::new();
    if let Some(row_list) = child(condition, "FilterRow") {
        for row in kids(row_list) {
            if row.tag_name().name() != "SimpleFilterRow" {
                continue;
            }
            let mut item = Map::new();
            put_str(&mut item, "fieldName", text(row, "FieldName"));
            put_int(
                &mut item,
                "compareType",
                text(row, "CompareType").and_then(|v| int_text(&v)),
            );
            put_str(&mut item, "logic", text(row, "Logic"));
            if let Some(values) = child(row, "Value") {
                let list: Vec<Value> = kids(values)
                    .filter(|c| c.tag_name().name() == "FilterValue")
                    .map(|value| {
                        let mut entry = Map::new();
                        put_str(&mut entry, "id", text(value, "Id"));
                        put_str(&mut entry, "value", text(value, "Value"));
                        Value::Object(entry)
                    })
                    .collect();
                if !list.is_empty() {
                    item.insert("values".into(), Value::Array(list));
                }
            }
            put_str(&mut item, "id", text(row, "Id"));
            rows.push(Value::Object(item));
        }
    }
    if !rows.is_empty() {
        map.insert("rows".into(), Value::Array(rows));
    }
    if map.is_empty() {
        None
    } else {
        Some(Value::Object(map))
    }
}

fn convert_item_types(node: Node<'_, '_>) -> Option<Vec<Value>> {
    let items = child(node, "ItemTypes")?;
    let list: Vec<Value> = kids(items)
        .filter(|c| c.tag_name().name() == "ItemClass")
        .map(|item| {
            let mut map = Map::new();
            put_str(&mut map, "basedata", text(item, "Basedata"));
            put_str(&mut map, "caption", text(item, "Caption"));
            put_str(&mut map, "baseEntityId", text(item, "BaseEntityId"));
            Value::Object(map)
        })
        .collect();
    if list.is_empty() { None } else { Some(list) }
}
