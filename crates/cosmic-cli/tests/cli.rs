//! CLI 集成测试：信封、退出码、只读守卫、元数据样本与 lib 索引。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use assert_cmd::assert::Assert;
use predicates::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;

const VALID_CONFIG: &str = r#"{
  "user": "tester",
  "appId": "demo_app",
  "appSecret": "fake-secret",
  "defaultEnv": "demo_uat"
}"#;

const VALID_ENVIRONMENTS: &str = r#"[
  {
    "id": "demo_uat",
    "name": "测试环境",
    "domain": "https://example.com/ierp",
    "tenantid": "demo-ierp",
    "accountId": "acct"
  }
]"#;

fn cosmic(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("cosmic-dev-helper").expect("binary cosmic-dev-helper");
    cmd.env("COSMIC_HOME", home)
        .env_remove("COSMIC_CONFIG")
        .env_remove("COSMIC_ENV")
        .env_remove("COSMIC_WORKSPACE")
        .env_remove("COSMIC_LOG_LEVEL");
    cmd
}

fn write_home_config(home: &Path, config: &str, environments: Option<&str>) {
    let dir = home.join("config");
    fs::create_dir_all(&dir).expect("config dir");
    fs::write(dir.join("config.json"), config).expect("config.json");
    if let Some(environments) = environments {
        fs::write(dir.join("environments.json"), environments).expect("environments.json");
    }
}

fn stdout_json(assert: &Assert) -> Value {
    serde_json::from_slice(&assert.get_output().stdout).expect("stdout 是单个 JSON")
}

fn assert_success(json: &Value) {
    assert_eq!(json["success"], Value::Bool(true), "{json}");
    assert!(json["error"].is_null(), "{json}");
    assert!(json["execution"]["requestId"].is_string(), "{json}");
    assert!(json["execution"]["toolVersion"].is_string(), "{json}");
}

fn assert_stdout_matches_output(assert: &Assert, out_path: &Path) {
    let mut stdout_value = stdout_json(assert);
    let mut file_value: Value =
        serde_json::from_str(&fs::read_to_string(out_path).expect("output file"))
            .expect("file json");
    stdout_value["execution"]["durationMs"] = Value::from(0);
    file_value["execution"]["durationMs"] = Value::from(0);
    assert_eq!(stdout_value, file_value);
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn metadata_file(relative: &str) -> PathBuf {
    repo_root().join("metadata").join(relative)
}

fn write_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        writer.start_file(*name, options).expect("start");
        writer.write_all(bytes).expect("write");
    }
    writer.finish().expect("finish").into_inner()
}

fn first_tag_text(content: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = content.find(&open)? + open.len();
    let end = content[start..].find(&close)? + start;
    Some(content[start..end].to_string())
}

fn assert_unique(items: impl Iterator<Item = String>) {
    let items: Vec<String> = items.collect();
    let mut unique = items.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(items.len(), unique.len(), "存在重复条目");
}

#[test]
fn help_and_version_exit_zero() {
    let home = TempDir::new().expect("temp");
    cosmic(home.path())
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage"));
    cosmic(home.path())
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("cosmic-dev-helper"));
}

#[test]
fn unknown_command_returns_invalid_argument_envelope() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path()).arg("nope").assert().code(2);
    let json = stdout_json(&assert);
    assert_eq!(json["success"], Value::Bool(false));
    assert_eq!(json["data"], json!({}));
    assert_eq!(
        json["error"]["code"],
        Value::String("INVALID_ARGUMENT".into())
    );
    assert!(json["error"]["hint"].is_string());
    assert_eq!(json["execution"]["command"], "cli");
}

#[test]
fn missing_required_argument_is_exit_2() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args(["sql", "query", "--sql", "SELECT 1"])
        .assert()
        .code(2);
    let json = stdout_json(&assert);
    assert_eq!(
        json["error"]["code"],
        Value::String("INVALID_ARGUMENT".into())
    );
}

#[test]
fn missing_config_is_exit_3() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path()).args(["env", "list"]).assert().code(3);
    let json = stdout_json(&assert);
    assert_eq!(
        json["error"]["code"],
        Value::String("CONFIG_NOT_FOUND".into())
    );
}

#[test]
fn env_init_bootstraps_missing_config() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path()).args(["env", "init"]).assert().success();
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"], json!({}));
    let config_dir = home.path().join("config");
    assert!(config_dir.join("config.json").is_file());
    assert!(config_dir.join("environments.json").is_file());
    assert!(config_dir.join("workspaces-registry.json").is_file());
    cosmic(home.path()).args(["env", "list"]).assert().success();
}

#[test]
fn sql_dry_run_needs_no_config() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "SELECT fid FROM t_sec_user WHERE fid = 1;",
            "--dry-run",
        ])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["allowed"], Value::Bool(true));
    assert_eq!(
        json["data"]["normalizedFirstKeyword"],
        Value::String("SELECT".into())
    );
    assert_eq!(json["data"]["dbRoute"], Value::String("sys".into()));
    assert_eq!(json["execution"]["command"], "sql.query");
    assert!(json["execution"]["env"].is_null());
}

#[test]
fn sql_guard_rejects_dml_with_exit_7() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "DELETE FROM t_sec_user",
            "--dry-run",
        ])
        .assert()
        .code(7);
    let json = stdout_json(&assert);
    assert_eq!(json["error"]["code"], Value::String("SQL_REJECTED".into()));
    assert_eq!(json["data"], json!({}));

    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "SELECT 1; SELECT 2;",
            "--dry-run",
        ])
        .assert()
        .code(7);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("SQL_REJECTED".into())
    );
}

#[test]
fn sql_input_conflict_is_exit_2() {
    let home = TempDir::new().expect("temp");
    let sql_file = home.path().join("q.sql");
    fs::write(&sql_file, "SELECT 1").expect("sql file");
    let assert = cosmic(home.path())
        .args(["sql", "query", "--db-route", "sys", "--sql", "SELECT 1"])
        .arg("--file")
        .arg(&sql_file)
        .assert()
        .code(2);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("SQL_INPUT_CONFLICT".into())
    );
}

#[test]
fn env_list_returns_environments() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, Some(VALID_ENVIRONMENTS));
    let assert = cosmic(home.path()).args(["env", "list"]).assert().code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["environments"][0]["id"], "demo_uat");
    assert_eq!(
        json["data"]["environments"][0]["default"],
        Value::Bool(true)
    );
    assert_eq!(json["execution"]["command"], "env.list");
    assert!(json["execution"]["env"].is_null());
}

#[test]
fn env_list_hides_environment_level_secret() {
    let home = TempDir::new().expect("temp");
    let environments = VALID_ENVIRONMENTS.replace(
        "\"accountId\": \"acct\"",
        "\"accountId\": \"acct\", \"appSecret\": \"env-only-secret\"",
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));
    let assert = cosmic(home.path()).args(["env", "list"]).assert().code(0);
    let json = stdout_json(&assert);
    assert_eq!(json["data"]["environments"][0]["id"], "demo_uat");
    assert!(json["data"]["environments"][0].get("appSecret").is_none());
    assert!(!String::from_utf8_lossy(&assert.get_output().stdout).contains("env-only-secret"));
}

#[test]
fn env_show_redacts_secret_by_default() {
    let home = TempDir::new().expect("temp");
    let environments = VALID_ENVIRONMENTS.replace(
        "\"accountId\": \"acct\"",
        "\"accountId\": \"acct\", \"appSecret\": \"env-only-secret\"",
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));
    let assert = cosmic(home.path())
        .args(["env", "show", "--id", "demo_uat"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["id"], "demo_uat");
    assert_eq!(json["data"]["tenantid"], "demo-ierp");
    assert!(json["data"]["appSecret"].is_null());
    assert!(!String::from_utf8_lossy(&assert.get_output().stdout).contains("env-only-secret"));
    assert_eq!(json["execution"]["env"], "demo_uat");

    let assert = cosmic(home.path())
        .args(["env", "show", "--id", "demo_uat", "--show-secrets"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_eq!(json["data"]["appSecret"], "env-only-secret");
}

#[test]
fn env_show_unknown_id_is_exit_3() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, Some(VALID_ENVIRONMENTS));
    let assert = cosmic(home.path())
        .args(["env", "show", "--id", "nope"])
        .assert()
        .code(3);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("ENV_NOT_FOUND".into())
    );
}

#[test]
fn env_add_invalid_domain_writes_nothing() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, None);
    let assert = cosmic(home.path())
        .args([
            "env",
            "add",
            "--id",
            "new_env",
            "--name",
            "新环境",
            "--domain",
            "https://example.com",
            "--account-id",
            "acct",
            "--tenantid",
            "ierp",
        ])
        .assert()
        .code(2);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("CONFIG_INVALID_DOMAIN".into())
    );
    assert!(!home.path().join("config/environments.json").exists());
}

#[test]
fn env_add_secret_argument_conflict_is_exit_2() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, None);
    let assert = cosmic(home.path())
        .args([
            "env",
            "add",
            "--id",
            "new_env",
            "--name",
            "新环境",
            "--domain",
            "https://example.com/ierp",
            "--account-id",
            "acct",
            "--tenantid",
            "ierp",
            "--app-secret",
            "inline-secret",
            "--app-secret-stdin",
        ])
        .assert()
        .code(2);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("INVALID_ARGUMENT".into())
    );
    assert!(!home.path().join("config/environments.json").exists());
}

#[test]
fn env_add_empty_stdin_secret_is_rejected() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, None);
    let assert = cosmic(home.path())
        .args([
            "env",
            "add",
            "--id",
            "new_env",
            "--name",
            "新环境",
            "--domain",
            "https://example.com/ierp",
            "--account-id",
            "acct",
            "--tenantid",
            "ierp",
            "--app-secret-stdin",
        ])
        .write_stdin("")
        .assert()
        .code(2);
    let json = stdout_json(&assert);
    assert_eq!(
        json["error"]["code"],
        Value::String("INVALID_ARGUMENT".into())
    );
    assert!(!home.path().join("config/environments.json").exists());
}

#[test]
fn duplicate_env_ids_are_rejected() {
    let home = TempDir::new().expect("temp");
    let duplicated = r#"[
      {"id":"a","name":"A","domain":"https://example.com/ierp","tenantid":"ierp","accountId":"acct"},
      {"id":"a","name":"A2","domain":"https://example.com/ierp","tenantid":"ierp","accountId":"acct"}
    ]"#;
    write_home_config(home.path(), VALID_CONFIG, Some(duplicated));
    let assert = cosmic(home.path()).args(["env", "list"]).assert().code(2);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("CONFIG_DUPLICATE_ID".into())
    );
}

#[test]
fn output_flag_writes_identical_envelope() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, Some(VALID_ENVIRONMENTS));
    let out_path = home.path().join("envelope.json");
    let assert = cosmic(home.path())
        .args(["env", "list", "--output"])
        .arg(&out_path)
        .assert()
        .code(0);
    assert_stdout_matches_output(&assert, &out_path);
}

#[test]
fn metadata_local_output_writes_identical_envelope() {
    let home = TempDir::new().expect("temp");
    let path = metadata_file("forms/demo_paybill.xml");
    let out_path = home.path().join("metadata.json");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .arg("--output")
        .arg(&out_path)
        .assert()
        .code(0);
    assert_stdout_matches_output(&assert, &out_path);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["docId"], "demo_paybill");
}

#[test]
fn sql_query_output_writes_identical_envelope() {
    let home = TempDir::new().expect("temp");
    let out_path = home.path().join("sql.json");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "SELECT 1",
            "--dry-run",
            "--output",
        ])
        .arg(&out_path)
        .assert()
        .code(0);
    assert_stdout_matches_output(&assert, &out_path);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["allowed"], Value::Bool(true));
}

#[test]
fn metadata_remote_commands_require_env() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, Some(VALID_ENVIRONMENTS));
    for args in [
        vec!["metadata", "form", "--form", "demo_paybill"],
        vec!["metadata", "entity", "--entity", "DEMO-ENTITY-001"],
    ] {
        let assert = cosmic(home.path()).args(args).assert().code(2);
        let json = stdout_json(&assert);
        assert_eq!(
            json["error"]["code"],
            Value::String("INVALID_ARGUMENT".into())
        );
        assert!(
            json["error"]["message"]
                .as_str()
                .expect("message")
                .contains("--env")
        );
    }
}

#[test]
fn metadata_local_form_fixture() {
    let home = TempDir::new().expect("temp");
    let path = metadata_file("forms/demo_paybill.xml");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(json["execution"]["command"], "metadata.local");
    assert!(json["execution"]["env"].is_null());
    assert_eq!(data["docId"], "demo_paybill");
    assert_eq!(data["identity"]["entityId"], "DEMO-ENTITY-001");
    assert_eq!(data["classification"]["role"], "form");
    assert_eq!(data["classification"]["domain"], "bill");
    assert_eq!(data["meta"]["schemaVersion"], "1.0.0");
    assert_eq!(data["meta"]["truncated"], Value::Bool(false));

    let pages = data["pages"].as_array().expect("pages");
    assert_eq!(pages.len(), 4);
    let views: Vec<&str> = data["meta"]["views"]
        .as_array()
        .expect("views")
        .iter()
        .map(|view| view["view"].as_str().expect("view"))
        .collect();
    assert_eq!(views, ["pcForm", "pcList", "mobForm", "mobList"]);
    assert_eq!(pages[0]["entityId"], "DEMO-ENTITY-001");
    // 模板页面的 EntityId 与表单根 EntityId 不同，页面与实体保持分离。
    assert_eq!(pages[2]["entityId"], "DEMO-ENTITY-TPL");
    assert_ne!(pages[2]["entityId"], data["identity"]["entityId"]);

    assert_unique(pages.iter().map(|page| page["id"].to_string()));
    assert_unique(
        data["relations"]
            .as_array()
            .expect("relations")
            .iter()
            .map(|relation| relation.to_string()),
    );

    let xml = fs::read_to_string(&path).expect("form xml");
    assert_eq!(
        first_tag_text(&xml, "EntityId").as_deref(),
        Some("DEMO-ENTITY-001")
    );
    assert!(xml.contains("<EntityId>DEMO-ENTITY-TPL</EntityId>"));
    for page in pages {
        let key = page["key"].as_str().expect("page key");
        assert!(
            xml.contains(&format!("<Key>{key}</Key>")),
            "页面 {key} 不在 XML 中"
        );
    }
}

#[test]
fn metadata_local_entity_fixture() {
    let home = TempDir::new().expect("temp");
    let path = metadata_file("entities/demo_paybill.xml");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(data["docId"], "DEMO-ENTITY-001");
    assert_eq!(data["identity"]["entityId"], "DEMO-ENTITY-001");
    assert_eq!(data["classification"]["role"], "entity");
    assert_eq!(data["classification"]["domain"], "bill");
    assert!(data["pages"].as_array().expect("pages").is_empty());

    let objects = data["businessObjects"].as_array().expect("bos");
    assert_eq!(objects.len(), 1);
    let object = &objects[0];
    assert_eq!(object["id"], "DEMO-ENTITY-001");
    assert_eq!(object["kind"], "BillEntity");
    let entries = object["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    let fields = object["fields"].as_array().expect("fields");
    assert!(!fields.is_empty());
    let operations = object["operations"].as_array().expect("operations");
    assert!(!operations.is_empty());

    let mut field_ids: Vec<String> = fields
        .iter()
        .map(|field| field["id"].as_str().expect("field id").to_string())
        .collect();
    for entry in entries {
        for field in entry["fields"].as_array().expect("entry fields") {
            field_ids.push(field["id"].as_str().expect("field id").to_string());
        }
    }
    assert_eq!(field_ids.len(), 4);
    assert_unique(field_ids.iter().cloned());
    assert_unique(
        operations
            .iter()
            .map(|operation| operation["id"].as_str().expect("op id").to_string()),
    );

    let xml = fs::read_to_string(&path).expect("entity xml");
    assert!(xml.contains("<Id>DEMO-ENTITY-001</Id>"));
    let first_field_name = fields[0]["name"].as_str().expect("field name");
    assert!(
        xml.contains(first_field_name),
        "字段 {first_field_name} 不在 XML 中"
    );
}

#[test]
fn metadata_local_deploy_fixture() {
    let home = TempDir::new().expect("temp");
    let path = metadata_file("loca/demo_paybill.dym");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(data["docId"], "demo_paybill");
    assert_eq!(data["classification"]["role"], "deploy");
    assert_eq!(data["meta"]["stats"]["designs"], Value::from(2));
    assert_eq!(data["meta"]["stats"]["forms"], Value::from(1));
    assert_eq!(data["meta"]["stats"]["entities"], Value::from(1));

    let designs = data["deploy"]["designs"].as_array().expect("designs");
    assert_eq!(designs.len(), 2);
    assert_eq!(designs[0]["role"], "form");
    assert_eq!(designs[1]["role"], "entity");
    let document = &designs[0]["document"];
    assert_eq!(document["docId"], "demo_paybill");
    let pages = document["pages"].as_array().expect("pages");
    assert!(!pages.is_empty());
    // 扩展表单的控件可能引用基础表单容器，保留为 orphanControls。
    let orphan_count: usize = pages
        .iter()
        .map(|page| page["orphanControls"].as_array().map(Vec::len).unwrap_or(0))
        .sum();
    assert!(orphan_count > 0);

    let xml = fs::read_to_string(&path).expect("deploy xml");
    assert!(xml.contains("<DesignFormMeta>"));
    assert!(xml.contains("<DesignEntityMeta>"));
}

#[test]
fn metadata_local_missing_file_is_exit_5() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(home.path().join("missing.xml"))
        .assert()
        .code(5);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("LOCAL_FILE_READ_FAILED".into())
    );
}

#[test]
fn metadata_local_xml_output_writes_raw_bytes() {
    let home = TempDir::new().expect("temp");
    let xml_path = home.path().join("form.xml");
    let bytes = b"<?xml version=\"1.0\"?><FormMetadata><Number>x</Number></FormMetadata>";
    fs::write(&xml_path, bytes).expect("xml file");
    let out_path = home.path().join("out").join("copy.xml");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&xml_path)
        .arg("--format")
        .arg("xml")
        .arg("--output")
        .arg(&out_path)
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    assert_eq!(json["data"]["format"], Value::String("xml".into()));
    assert_eq!(json["data"]["bytes"], Value::from(bytes.len() as u64));
    assert!(
        json["data"]["output"]
            .as_str()
            .expect("output path")
            .ends_with("copy.xml")
    );
    assert_eq!(
        fs::read(&out_path).expect("written file").as_slice(),
        &bytes[..]
    );
}

#[test]
fn lib_init_reports_partial_success_with_exit_8() {
    let home = TempDir::new().expect("temp");
    let lib_dir = home.path().join("lib");
    fs::create_dir_all(&lib_dir).expect("lib dir");
    let jar = write_zip(&[("com/foo/Bar.class", b"bytes")]);
    fs::write(lib_dir.join("demo-api-1.0.jar"), jar).expect("good jar");
    fs::write(lib_dir.join("broken.jar"), b"not a zip").expect("broken jar");
    let environments = format!(
        r#"[{{
          "id": "demo_uat",
          "name": "测试环境",
          "domain": "https://example.com/ierp",
          "tenantid": "demo-ierp",
          "accountId": "acct",
          "lib_dir": "{}"
        }}]"#,
        lib_dir.display().to_string().replace('\\', "/")
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));

    let assert = cosmic(home.path()).args(["lib", "init"]).assert().code(8);
    let json = stdout_json(&assert);
    assert_eq!(json["success"], Value::Bool(true));
    assert_eq!(json["data"]["jarCount"], Value::from(1));
    assert_eq!(json["data"]["classCount"], Value::from(1));
    assert_eq!(json["data"]["skippedJarCount"], Value::from(1));
    assert_eq!(json["execution"]["command"], "lib.init");
    assert!(
        assert
            .get_output()
            .stderr
            .windows(b"PARTIAL_SUCCESS".len())
            .any(|window| window == b"PARTIAL_SUCCESS")
    );

    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "com.foo.Bar"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_eq!(json["data"]["matches"][0]["className"], "com.foo.Bar");
    assert_eq!(json["data"]["ambiguous"], Value::Bool(false));

    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "Missing"])
        .assert()
        .code(6);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("LIB_CLASS_NOT_FOUND".into())
    );
}

#[test]
fn lib_find_supports_package_and_jar_filters() {
    let home = TempDir::new().expect("temp");
    let lib_dir = home.path().join("lib");
    fs::create_dir_all(&lib_dir).expect("lib dir");
    fs::write(
        lib_dir.join("a.jar"),
        write_zip(&[("com/a/Dup.class", b"a")]),
    )
    .expect("a jar");
    fs::write(
        lib_dir.join("b.jar"),
        write_zip(&[("com/b/Dup.class", b"b")]),
    )
    .expect("b jar");
    let environments = format!(
        r#"[{{
          "id": "demo_uat",
          "name": "测试环境",
          "domain": "https://example.com/ierp",
          "tenantid": "demo-ierp",
          "accountId": "acct",
          "lib_dir": "{}"
        }}]"#,
        lib_dir.display().to_string().replace('\\', "/")
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));
    cosmic(home.path()).args(["lib", "init"]).assert().code(0);

    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "Dup"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_eq!(
        json["data"]["matches"].as_array().expect("matches").len(),
        2
    );
    assert_eq!(json["data"]["ambiguous"], Value::Bool(true));

    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "Dup", "--package", "com.a"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_eq!(
        json["data"]["matches"].as_array().expect("matches").len(),
        1
    );
    assert_eq!(json["data"]["matches"][0]["className"], "com.a.Dup");
    assert_eq!(json["data"]["ambiguous"], Value::Bool(false));

    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "Dup", "--jar-name", "b.jar"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_eq!(json["data"]["matches"][0]["className"], "com.b.Dup");
    assert_eq!(json["data"]["matches"][0]["jarName"], "b.jar");
}

#[test]
fn lib_sync_preview_reports_jar_list() {
    let home = TempDir::new().expect("temp");
    let lib_dir = home.path().join("lib");
    fs::create_dir_all(&lib_dir).expect("lib dir");
    fs::write(
        lib_dir.join("a.jar"),
        write_zip(&[("com/a/Old.class", b"old")]),
    )
    .expect("a jar");
    let environments = format!(
        r#"[{{
          "id": "demo_uat",
          "name": "测试环境",
          "domain": "https://example.com/ierp",
          "tenantid": "demo-ierp",
          "accountId": "acct",
          "lib_dir": "{}"
        }}]"#,
        lib_dir.display().to_string().replace('\\', "/")
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));
    cosmic(home.path()).args(["lib", "init"]).assert().code(0);

    fs::write(
        lib_dir.join("a.jar"),
        write_zip(&[("com/a/Old.class", b"old"), ("com/a/New.class", b"new")]),
    )
    .expect("rewritten a jar");
    fs::write(
        lib_dir.join("c.jar"),
        write_zip(&[("com/c/Fresh.class", b"fresh")]),
    )
    .expect("c jar");

    let assert = cosmic(home.path())
        .args(["lib", "sync", "--preview"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(data["preview"], Value::Bool(true));
    assert_eq!(data["added"], Value::from(1));
    assert_eq!(data["updated"], Value::from(1));
    assert_eq!(data["removed"], Value::from(0));
    assert_eq!(data["unchanged"], Value::from(0));
    let jar_list = data["jarList"].as_array().expect("jarList");
    assert_eq!(jar_list.len(), 2);
    let updated = jar_list
        .iter()
        .find(|item| item["jarName"] == "a.jar")
        .expect("updated a.jar");
    assert!(updated["oldSha256"].is_string());
    assert!(updated["sha256"].is_string());
    assert_ne!(updated["oldSha256"], updated["sha256"]);
    assert_eq!(updated["catalog"], "");
    let update_time = updated["updateTime"].as_str().expect("updateTime");
    assert!(update_time.ends_with('Z') && update_time.contains('T'));
    let added = jar_list
        .iter()
        .find(|item| item["jarName"] == "c.jar")
        .expect("added c.jar");
    assert!(added["oldSha256"].is_null());

    // 预览不落库：新类仍不在索引中。
    let assert = cosmic(home.path())
        .args(["lib", "find", "--class", "com.a.New"])
        .assert()
        .code(6);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("LIB_CLASS_NOT_FOUND".into())
    );

    let assert = cosmic(home.path()).args(["lib", "sync"]).assert().code(0);
    let json = stdout_json(&assert);
    assert_eq!(json["data"]["preview"], Value::Bool(false));
    cosmic(home.path())
        .args(["lib", "find", "--class", "com.a.New"])
        .assert()
        .code(0);
    cosmic(home.path())
        .args(["lib", "find", "--class", "com.c.Fresh"])
        .assert()
        .code(0);
}

#[test]
fn lib_source_reads_sources_jar() {
    let home = TempDir::new().expect("temp");
    let lib_dir = home.path().join("lib");
    fs::create_dir_all(&lib_dir).expect("lib dir");
    fs::write(
        lib_dir.join("demo-api-1.0-sources.jar"),
        write_zip(&[(
            "com/foo/Bar.java",
            b"package com.foo;\npublic class Bar {}\n",
        )]),
    )
    .expect("sources jar");
    let environments = format!(
        r#"[{{
          "id": "demo_uat",
          "name": "测试环境",
          "domain": "https://example.com/ierp",
          "tenantid": "demo-ierp",
          "accountId": "acct",
          "lib_dir": "{}"
        }}]"#,
        lib_dir.display().to_string().replace('\\', "/")
    );
    write_home_config(home.path(), VALID_CONFIG, Some(&environments));
    cosmic(home.path()).args(["lib", "init"]).assert().code(0);

    let assert = cosmic(home.path())
        .args(["lib", "source", "--class", "com.foo.Bar"])
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(data["className"], "com.foo.Bar");
    assert_eq!(data["packageName"], "com.foo");
    assert_eq!(data["sourceInfo"]["sourceType"], "sources_jar");
    assert_eq!(data["sourceInfo"]["jarName"], "demo-api-1.0-sources.jar");
    assert_eq!(data["sourceInfo"]["cached"], Value::Bool(true));
    assert_eq!(data["sourceInfo"]["truncated"], Value::Bool(false));
    assert!(
        data["source"]
            .as_str()
            .expect("source")
            .contains("public class Bar")
    );

    let assert = cosmic(home.path())
        .args(["lib", "source", "--class", "com.foo.Bar"])
        .assert()
        .code(0);
    assert_eq!(
        stdout_json(&assert)["data"]["sourceInfo"]["sourceType"],
        "cache"
    );

    let assert = cosmic(home.path())
        .args([
            "lib",
            "source",
            "--class",
            "com.foo.Bar",
            "--jar-id",
            "x",
            "--jar-name",
            "demo-api-1.0-sources.jar",
        ])
        .assert()
        .code(2);
    assert_eq!(
        stdout_json(&assert)["error"]["code"],
        Value::String("INVALID_ARGUMENT".into())
    );
}

#[test]
fn output_summary_prints_summary_and_writes_full_envelope() {
    let home = TempDir::new().expect("temp");
    write_home_config(home.path(), VALID_CONFIG, Some(VALID_ENVIRONMENTS));
    let out_path = home.path().join("envelope.json");
    let assert = cosmic(home.path())
        .args(["env", "list", "--output"])
        .arg(&out_path)
        .arg("--output-summary")
        .assert()
        .code(0);
    let stdout = stdout_json(&assert);
    assert_success(&stdout);
    assert_eq!(
        stdout["data"]["output"],
        Value::String(out_path.display().to_string())
    );
    assert_eq!(stdout["data"]["format"], "json");
    assert!(stdout["data"]["bytes"].as_u64().expect("bytes") > 0);
    assert!(stdout["data"].get("environments").is_none());
    assert_eq!(stdout["execution"]["command"], "env.list");

    let file_value: Value =
        serde_json::from_str(&fs::read_to_string(&out_path).expect("output file")).expect("json");
    assert_success(&file_value);
    assert_eq!(file_value["data"]["environments"][0]["id"], "demo_uat");
}

#[test]
fn failure_with_output_writes_error_envelope() {
    let home = TempDir::new().expect("temp");
    let out_path = home.path().join("error.json");
    let missing = home.path().join("missing.xml");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&missing)
        .arg("--output")
        .arg(&out_path)
        .assert()
        .code(5);
    let stdout = stdout_json(&assert);
    assert_eq!(stdout["success"], Value::Bool(false));
    assert_eq!(stdout["error"]["code"], "LOCAL_FILE_READ_FAILED");

    let file_value: Value =
        serde_json::from_str(&fs::read_to_string(&out_path).expect("error file")).expect("json");
    assert_eq!(file_value["success"], Value::Bool(false));
    assert_eq!(file_value["error"]["code"], "LOCAL_FILE_READ_FAILED");
}

#[test]
fn metadata_local_summary_is_compact() {
    let home = TempDir::new().expect("temp");
    let path = metadata_file("entities/demo_paybill.xml");
    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .arg("--summary")
        .assert()
        .code(0);
    let json = stdout_json(&assert);
    assert_success(&json);
    let data = &json["data"];
    assert_eq!(data["docId"], "DEMO-ENTITY-001");
    assert_eq!(data["identity"]["entityId"], "DEMO-ENTITY-001");
    assert_eq!(data["classification"]["role"], "entity");
    assert!(data["stats"].is_object());
    assert!(data.get("pages").is_none());
    let object = &data["businessObjects"][0];
    assert_eq!(object["kind"], "BillEntity");
    assert!(object["storage"].is_object());
    assert!(object["fieldCount"].as_u64().expect("fieldCount") > 0);
    assert!(object.get("fields").is_none());
    let entry = &object["entries"][0];
    assert!(entry["fieldCount"].as_u64().expect("entry fieldCount") > 0);
    assert!(entry.get("fields").is_none());

    let assert = cosmic(home.path())
        .args(["metadata", "local", "--file"])
        .arg(&path)
        .args(["--format", "xml", "--summary"])
        .assert()
        .code(2);
    assert_eq!(stdout_json(&assert)["error"]["code"], "FORMAT_CONFLICT");
}

#[test]
fn sql_query_rejects_select_star_locally() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "SELECT * FROM t_demo",
            "--dry-run",
        ])
        .assert()
        .code(7);
    let json = stdout_json(&assert);
    assert_eq!(json["error"]["code"], "SQL_REJECTED");
    assert_eq!(json["error"]["details"]["reason"], "SELECT_STAR");
    assert!(
        json["error"]["hint"]
            .as_str()
            .expect("hint")
            .contains("sql columns")
    );
}

#[test]
fn sql_query_max_rows_zero_is_rejected() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "query",
            "--db-route",
            "sys",
            "--sql",
            "SELECT 1",
            "--max-rows",
            "0",
            "--dry-run",
        ])
        .assert()
        .code(2);
    assert_eq!(stdout_json(&assert)["error"]["code"], "INVALID_ARGUMENT");
}

#[test]
fn sql_columns_validates_identifiers_before_remote_call() {
    let home = TempDir::new().expect("temp");
    let assert = cosmic(home.path())
        .args([
            "sql",
            "columns",
            "--db-route",
            "sys",
            "--table",
            "t_demo; DROP TABLE x",
        ])
        .assert()
        .code(2);
    let json = stdout_json(&assert);
    assert_eq!(json["error"]["code"], "INVALID_ARGUMENT");
    assert_eq!(json["error"]["details"]["reason"], "INVALID_IDENTIFIER");

    let assert = cosmic(home.path())
        .args([
            "sql",
            "columns",
            "--db-route",
            "sys",
            "--table",
            "t_demo",
            "--schema",
            "bad schema",
        ])
        .assert()
        .code(2);
    assert_eq!(stdout_json(&assert)["error"]["code"], "INVALID_ARGUMENT");
}
