//! Bundled example checks: the committed examples/ reports (report.svg, report.json, report.md)
//! must reproduce byte-for-byte with the Rust binary, and their figures must stay documented.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use cofold_eval::json::{self, JsonValue};

const BIN: &str = env!("CARGO_BIN_EXE_cofold-eval");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn examples_reproduce_committed_reports_byte_for_byte() {
    let dir = std::env::temp_dir().join(format!("cofold_examples_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let svg = dir.join("report.svg");
    let js = dir.join("report.json");
    let md = dir.join("report.md");
    let out = Command::new(BIN)
        .args([
            "compare",
            "examples/OFold-High.csv",
            "examples/OpenDDE-v2.csv",
            "--group-by",
            "format",
            "--cdr-col",
            "cdr_h3_len",
            "--svg",
            svg.to_str().unwrap(),
            "--json-out",
            js.to_str().unwrap(),
            "--markdown-out",
            md.to_str().unwrap(),
            "--quiet",
        ])
        .current_dir(root())
        .output()
        .expect("run binary");
    assert!(
        out.status.success(),
        "compare failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (fresh, name) in [
        (fs::read_to_string(&svg).unwrap(), "report.svg"),
        (fs::read_to_string(&js).unwrap(), "report.json"),
        (fs::read_to_string(&md).unwrap(), "report.md"),
    ] {
        let committed = fs::read_to_string(root().join("examples").join(name)).unwrap();
        assert_eq!(
            fresh, committed,
            "{name} is stale — regenerate it with the documented command"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn committed_report_json_figures() {
    let text = fs::read_to_string(root().join("examples").join("report.json")).unwrap();
    let payload = json::parse(&text).unwrap();
    assert_eq!(
        payload.get("tool"),
        Some(&JsonValue::Str("cofold-eval".to_string()))
    );
    assert_eq!(
        payload.get("version"),
        Some(&JsonValue::Str("0.2.0".to_string()))
    );
    let params = payload.get("parameters").unwrap();
    assert_eq!(params.get("n_boot"), Some(&JsonValue::Int(20000)));
    assert_eq!(params.get("seed"), Some(&JsonValue::Int(42)));
    let targets = payload.get("targets").unwrap();
    assert_eq!(targets.get("rows_a"), Some(&JsonValue::Int(122)));
    assert_eq!(targets.get("rows_b"), Some(&JsonValue::Int(120)));
    assert_eq!(targets.get("paired"), Some(&JsonValue::Int(117)));
    assert_eq!(
        targets.get("only_in_a").unwrap().get("count"),
        Some(&JsonValue::Int(5))
    );
    assert_eq!(
        targets.get("only_in_b").unwrap().get("count"),
        Some(&JsonValue::Int(2))
    );
    assert_eq!(
        targets.get("duplicates_b").unwrap().get("count"),
        Some(&JsonValue::Int(1))
    );
    let diff = payload.get("summary").unwrap().get("difference").unwrap();
    assert_eq!(
        diff.get("definition"),
        Some(&JsonValue::Str("model_a - model_b".to_string()))
    );
    assert_eq!(diff.get("significant"), Some(&JsonValue::Bool(true)));
    assert_eq!(diff.get("t_df"), Some(&JsonValue::Int(116)));
    let breakdowns = payload.get("breakdowns").unwrap().as_array().unwrap();
    assert_eq!(breakdowns.len(), 2);
    assert_eq!(
        breakdowns[0].get("column"),
        Some(&JsonValue::Str("format".to_string()))
    );
    assert_eq!(
        breakdowns[1].get("column"),
        Some(&JsonValue::Str("cdr_h3_len".to_string()))
    );
    let groups = breakdowns[0].get("groups").unwrap().as_array().unwrap();
    let labels: Vec<&str> = groups
        .iter()
        .map(|g| g.get("label").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(labels, vec!["Fab", "VHH"]);
}

#[test]
fn committed_report_markdown_and_svg_contain_key_figures() {
    let md = fs::read_to_string(root().join("examples").join("report.md")).unwrap();
    assert!(md.starts_with("## cofold-eval — paired benchmark report"));
    assert!(md.contains("| Paired targets | 117 |"));
    assert!(md.contains("**Verdict:** **OpenDDE-v2** is significantly better than OFold-High"));
    assert!(md.contains("### Breakdown by `format`"));
    assert!(md.contains("### Breakdown by CDR-H3 length (`cdr_h3_len`)"));

    let svg = fs::read_to_string(root().join("examples").join("report.svg")).unwrap();
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1080\" height=\""));
    assert!(svg.contains("cofold-eval v0.2.0"));
    assert!(svg.contains("OFold-High") && svg.contains("OpenDDE-v2"));
    assert!(svg.contains("Overall (paired)"));
    assert!(!svg.contains("<script") && !svg.contains("<style"));
    assert!(!svg.contains("/workspace") && !svg.contains("/tmp"));
}
