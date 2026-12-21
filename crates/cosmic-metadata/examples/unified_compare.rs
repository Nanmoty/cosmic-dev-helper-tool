//! 对比真实 XML 转换结果与样例 JSON（开发期校验用）。

use std::fs;
use std::path::PathBuf;

use cosmic_metadata::unified::{MetaSource, convert};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn diff(expected: &Value, actual: &Value, path: &str, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            for (key, value) in e {
                match a.get(key) {
                    Some(other) => diff(value, other, &format!("{path}.{key}"), out, limit),
                    None => out.push(format!(
                        "{path}.{key}: missing (expected {})",
                        summarize(value)
                    )),
                }
                if out.len() >= limit {
                    return;
                }
            }
            for key in a.keys() {
                if !e.contains_key(key) {
                    out.push(format!(
                        "{path}.{key}: extra (actual {})",
                        summarize(&a[key])
                    ));
                    if out.len() >= limit {
                        return;
                    }
                }
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            if e.len() != a.len() {
                out.push(format!("{path}: length {} vs {}", e.len(), a.len()));
                if out.len() >= limit {
                    return;
                }
            }
            for index in 0..e.len().min(a.len()) {
                diff(
                    &e[index],
                    &a[index],
                    &format!("{path}[{index}]"),
                    out,
                    limit,
                );
                if out.len() >= limit {
                    return;
                }
            }
        }
        _ => {
            if expected != actual {
                out.push(format!(
                    "{path}: {} vs {}",
                    summarize(expected),
                    summarize(actual)
                ));
            }
        }
    }
}

fn summarize(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    if text.len() > 120 {
        format!("{}…", &text[..120])
    } else {
        text
    }
}

fn main() {
    let root = repo_root();
    let sample_text =
        fs::read_to_string(root.join("docs/design/samples/unified-metadata-sample.json"))
            .expect("read sample");
    let sample: Value = serde_json::from_str(&sample_text).expect("parse sample");
    let documents = sample
        .get("documents")
        .and_then(Value::as_array)
        .expect("documents");
    let truncated = ["cas_payapplybill", "8b4t_cas_paybill_ext"];
    let only: Option<Vec<String>> = std::env::args().skip(1).collect::<Vec<_>>().into();
    let only = only.filter(|list| !list.is_empty());
    let mut failures = 0;
    for document in documents {
        let doc_id = document.get("docId").and_then(Value::as_str).unwrap_or("");
        if let Some(only) = &only
            && !only.iter().any(|item| item == doc_id)
        {
            continue;
        }
        if truncated.contains(&doc_id) && only.is_none() {
            println!("skip truncated doc {doc_id}");
            continue;
        }
        let sources_meta = document["meta"]["sources"].as_array().unwrap();
        let mut sources = Vec::new();
        for source in sources_meta {
            let path = source["path"].as_str().unwrap();
            let content = fs::read_to_string(root.join(path)).expect("read source xml");
            sources.push(MetaSource {
                path: path.to_string(),
                content,
            });
        }
        let actual = match convert(&sources) {
            Ok(value) => value,
            Err(err) => {
                println!("{doc_id}: convert error: {err}");
                failures += 1;
                continue;
            }
        };
        let mut diffs = Vec::new();
        diff(document, &actual, "$", &mut diffs, 15);
        if diffs.is_empty() {
            println!("{doc_id}: OK");
        } else {
            failures += 1;
            println!(
                "{doc_id}: {} diffs (first {}):",
                diffs.len(),
                diffs.len().min(15)
            );
            for line in &diffs {
                println!("  {line}");
            }
        }
    }
    if failures > 0 {
        std::process::exit(1);
    }
}
