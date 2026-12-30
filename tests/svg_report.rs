//! SVG report, Markdown report and verdict tests.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cofold_eval::analysis::{compare_files, CompareOptions};
use cofold_eval::report::{render_markdown, verdict};
use cofold_eval::svg::render_report_svg;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

const TABLE_A: &str = "target_id,format,cdr_h3_len,DockQ\nT1,Fab,10,0.60\nT2,Fab,12,0.70\nT3,VHH,15,0.50\nT4,VHH,20,0.40\nT5,Fab,9,0.30\n";
const TABLE_B: &str = "target_id,format,cdr_h3_len,DockQ\nT1,Fab,10,0.50\nT2,Fab,12,0.65\nT3,VHH,15,0.55\nT4,VHH,20,0.45\nT5,Fab,9,0.30\n";

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("cofold_svg_test_{}_{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn result_with_labels(label_a: &str, label_b: &str) -> cofold_eval::json::JsonValue {
    let dir = TempDir::new();
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    fs::write(&a, TABLE_A).unwrap();
    fs::write(&b, TABLE_B).unwrap();
    let opts = CompareOptions {
        label_a: Some(label_a.to_string()),
        label_b: Some(label_b.to_string()),
        group_cols: vec!["format".to_string()],
        cdr_col: Some("cdr_h3_len".to_string()),
        n_boot: 300,
        seed: 42,
        ..CompareOptions::default()
    };
    compare_files(a.to_str().unwrap(), b.to_str().unwrap(), &opts).unwrap()
}

#[test]
fn svg_is_well_formed_and_contains_report_parts() {
    let result = result_with_labels("Model <A> & friends", "Model B");
    let svg = render_report_svg(&result);
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1080\" height=\""));
    assert!(svg.contains("width=\"1080\""));
    let header_end = svg.find('>').unwrap();
    let header = &svg[..header_end];
    let height_part = header.split("height=\"").nth(1).unwrap();
    let height: i64 = height_part.split('"').next().unwrap().parse().unwrap();
    assert!(height > 600, "height {}", height);
    assert!(svg.ends_with("</svg>\n"));
    assert_eq!(svg.matches("<svg ").count(), 1);
    assert_eq!(svg.matches("</svg>").count(), 1);

    assert!(svg.contains("cofold-eval"));
    assert!(svg.contains("Paired difference (A − B) with 95% bootstrap CI"));
    assert!(svg.contains("Mean DockQ by group"));
    assert!(svg.contains("Threshold success rates by group"));
    assert!(svg.contains("Overall (paired)"));
    assert!(svg.contains("Fab") && svg.contains("VHH"));
    assert!(svg.contains("≤11") && svg.contains("12–16") && svg.contains("≥17"));
    assert!(
        svg.contains("Acceptable 0.23") && svg.contains("Medium 0.49") && svg.contains("High 0.80")
    );
    assert!(svg.contains("github.com/partrita/cofold-eval"));
    assert!(!svg.contains("<script"));
    assert!(!svg.contains("<style"));
}

#[test]
fn svg_escapes_user_labels() {
    let result = result_with_labels("Model <A> & friends", "Model B");
    let svg = render_report_svg(&result);
    assert!(svg.contains("Model &lt;A&gt; &amp; friends"));
    assert!(!svg.contains("Model <A> & friends"));
    // Every <text> element is closed and no raw user label survives unescaped.
    assert_eq!(
        svg.matches("<text ").count(),
        svg.matches("</text>").count()
    );
    assert!(!svg.contains("<A>"));
}

#[test]
fn svg_handles_single_target_group() {
    let dir = TempDir::new();
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    fs::write(
        &a,
        "target_id,format,DockQ\nT1,Solo,0.5\nT2,Duo,0.6\nT3,Duo,0.7\n",
    )
    .unwrap();
    fs::write(
        &b,
        "target_id,format,DockQ\nT1,Solo,0.55\nT2,Duo,0.62\nT3,Duo,0.65\n",
    )
    .unwrap();
    let opts = CompareOptions {
        group_cols: vec!["format".to_string()],
        n_boot: 200,
        seed: 1,
        ..CompareOptions::default()
    };
    let result = compare_files(a.to_str().unwrap(), b.to_str().unwrap(), &opts).unwrap();
    let svg = render_report_svg(&result);
    assert!(svg.contains("n/a"));
    assert!(svg.contains("Solo"));
}

#[test]
fn markdown_and_verdict() {
    let result = result_with_labels("Model <A> & friends", "Model B");
    let md = render_markdown(&result, None);
    assert!(md.starts_with("## cofold-eval"));
    assert!(md.contains("### Model summary"));
    assert!(md.contains("### Paired difference"));
    assert!(md.contains("### Breakdown by `format`"));
    assert!(md.contains("### Breakdown by CDR-H3 length (`cdr_h3_len`)"));
    assert!(md.contains("**Verdict:**"));
    assert!(verdict(&result).contains("Model B"));

    let md_with_svg = render_markdown(&result, Some("examples/report.svg"));
    assert!(md_with_svg.contains("![cofold-eval report](examples/report.svg)"));
}

#[test]
fn verdict_reports_no_significant_difference_when_identical() {
    let dir = TempDir::new();
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    let text = "target_id,DockQ\nT1,0.5\nT2,0.6\nT3,0.7\n";
    fs::write(&a, text).unwrap();
    fs::write(&b, text).unwrap();
    let opts = CompareOptions {
        n_boot: 200,
        seed: 1,
        ..CompareOptions::default()
    };
    let result = compare_files(a.to_str().unwrap(), b.to_str().unwrap(), &opts).unwrap();
    let summary = result.get("summary").unwrap();
    assert_eq!(
        summary.get("difference").unwrap().get("significant"),
        Some(&cofold_eval::json::JsonValue::Bool(false))
    );
    assert!(verdict(&result).contains("No statistically significant difference"));
}
