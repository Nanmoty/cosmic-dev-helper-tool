//! 真实元数据 XML 的统一 JSON 转换测试（表单/实体/部署）。

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use cosmic_metadata::unified::{MetaSource, convert, form_entity_id};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn source(relative: &str) -> MetaSource {
    let path = repo_root().join("metadata").join(relative);
    MetaSource {
        path: path.display().to_string(),
        content: fs::read_to_string(&path).expect("read metadata xml"),
    }
}

fn string_set(values: impl Iterator<Item = Value>) -> HashSet<String> {
    values
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect()
}

#[test]
fn form_entity_id_uses_root_not_template() {
    let form = source("forms/cas_payapplybill.xml");
    assert_eq!(
        form_entity_id(&form.content).expect("parse").as_deref(),
        Some("1G4PRG/KA6WK")
    );
    // 模板页面使用不同的 EntityId，不能作为实体元数据标识。
    assert!(form.content.contains("<EntityId>2PKNIG6QGCCI</EntityId>"));
}

#[test]
fn paired_form_and_entity_document() {
    let form_source = source("forms/8b4t_cas_paybill_ext.xml");
    let entity_source = source("entities/8b4t_cas_paybill_ext.xml");
    let document = convert(&[form_source, entity_source]).expect("convert");

    assert_eq!(document["docId"], "8b4t_cas_paybill_ext");
    assert_eq!(document["identity"]["entityId"], "2K5IJJLXW2U9");
    assert_eq!(document["classification"]["role"], "form");
    assert_eq!(
        document["classification"]["hasEntityLayer"],
        Value::Bool(true)
    );
    assert_eq!(document["classification"]["hasLayout"], Value::Bool(true));

    let sources = document["meta"]["sources"].as_array().expect("sources");
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0]["role"], "form");
    assert_eq!(sources[0]["rootTag"], "FormMetadata");
    assert_eq!(sources[1]["role"], "entity");
    assert_eq!(sources[1]["rootTag"], "EntityMetadata");

    let stats = &document["meta"]["stats"];
    assert_eq!(stats["businessObjects"], Value::from(1));
    assert_eq!(stats["entries"], Value::from(8));
    assert_eq!(stats["fields"], Value::from(680));
    assert_eq!(stats["pages"], Value::from(4));
    assert_eq!(stats["operations"], Value::from(210));

    let objects = document["businessObjects"].as_array().expect("bos");
    assert_eq!(objects.len(), 1);
    let object = &objects[0];
    assert_eq!(object["id"], "2K5IJJLXW2U9");
    assert_eq!(object["kind"], "BillEntity");
    assert_eq!(object["entries"].as_array().expect("entries").len(), 8);
    let header_fields = object["fields"].as_array().expect("fields");
    assert_eq!(header_fields.len(), 358);

    let mut field_ids = string_set(
        object["fields"]
            .as_array()
            .expect("fields")
            .iter()
            .map(|f| f["id"].clone()),
    );
    for entry in object["entries"].as_array().expect("entries") {
        field_ids.extend(string_set(
            entry["fields"]
                .as_array()
                .expect("entry fields")
                .iter()
                .map(|f| f["id"].clone()),
        ));
    }
    assert_eq!(field_ids.len(), 680);
    let operation_ids = string_set(
        object["operations"]
            .as_array()
            .expect("operations")
            .iter()
            .map(|o| o["id"].clone()),
    );
    assert_eq!(
        operation_ids.len(),
        object["operations"].as_array().expect("operations").len()
    );

    let pages = document["pages"].as_array().expect("pages");
    assert_eq!(pages.len(), 4);
    for page in pages {
        assert_eq!(page["entityId"], "2K5IJJLXW2U9");
    }
    let page_entities: Vec<&Value> = document["relations"]
        .as_array()
        .expect("relations")
        .iter()
        .filter(|relation| relation["type"] == "pageEntity")
        .map(|relation| &relation["resolved"])
        .collect();
    assert_eq!(page_entities.len(), 4);
    assert!(
        page_entities
            .iter()
            .all(|resolved| **resolved == Value::Bool(true))
    );

    let relations = document["relations"].as_array().expect("relations");
    let unique: HashSet<String> = relations.iter().map(ToString::to_string).collect();
    assert_eq!(unique.len(), relations.len(), "relations 存在重复");

    let entity_xml =
        fs::read_to_string(repo_root().join("metadata/entities/8b4t_cas_paybill_ext.xml"))
            .expect("entity xml");
    let field_name = header_fields[0]["name"].as_str().expect("field name");
    assert!(entity_xml.contains(field_name));
}

#[test]
fn template_entity_page_stays_separate() {
    let document = convert(&[
        source("forms/cas_payapplybill.xml"),
        source("entities/cas_payapplybill.xml"),
    ])
    .expect("convert");

    assert_eq!(document["identity"]["entityId"], "1G4PRG/KA6WK");
    let pages = document["pages"].as_array().expect("pages");
    let mob = pages
        .iter()
        .find(|page| page["view"] == "mobForm")
        .expect("mobForm page");
    assert_eq!(mob["entityId"], "2PKNIG6QGCCI");
    assert_ne!(mob["entityId"], document["identity"]["entityId"]);

    let mob_relation = document["relations"]
        .as_array()
        .expect("relations")
        .iter()
        .find(|relation| {
            relation["type"] == "pageEntity" && relation["to"] == "entity:2PKNIG6QGCCI"
        })
        .expect("template entity relation");
    assert_eq!(mob_relation["resolved"], Value::Bool(false));
}

#[test]
fn deploy_documents_keep_design_pairs_and_orphans() {
    for name in [
        "8b4t_bei_crosstrantyp_ext",
        "8b4t_bei_intelpay_ext",
        "8b4t_bei_intelrec_ext",
    ] {
        let deploy_source = source(&format!("loca/{name}.dym"));
        let document = convert(&[deploy_source]).expect("convert deploy");
        assert_eq!(document["docId"], name);
        assert_eq!(document["classification"]["role"], "deploy");
        assert_eq!(document["meta"]["stats"]["designs"], Value::from(2));
        assert_eq!(document["meta"]["stats"]["forms"], Value::from(1));
        assert_eq!(document["meta"]["stats"]["entities"], Value::from(1));

        let designs = document["deploy"]["designs"].as_array().expect("designs");
        assert_eq!(designs.len(), 2);
        assert_eq!(designs[0]["role"], "form");
        assert_eq!(designs[0]["design"]["number"], name);
        assert_eq!(designs[1]["role"], "entity");
        let pages = designs[0]["document"]["pages"]
            .as_array()
            .expect("paired form pages");
        assert!(!pages.is_empty());
        let orphan_count: usize = pages
            .iter()
            .map(|page| page["orphanControls"].as_array().map(Vec::len).unwrap_or(0))
            .sum();
        assert!(orphan_count > 0, "{name} 应保留未挂接控件");
    }
}
