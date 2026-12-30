//! End-to-end CLI tests against the compiled binary (stdout, stderr, exit codes, files).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use cofold_eval::helptext::{COMPARE_HELP, TOP_HELP, TOP_USAGE};
use cofold_eval::json::{self, JsonValue};

const BIN: &str = env!("CARGO_BIN_EXE_cofold-eval");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn example(name: &str) -> String {
    root()
        .join("examples")
        .join(name)
        .to_str()
        .unwrap()
        .to_string()
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(root())
        .output()
        .expect("run binary")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap_or(-1)
}

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path =
        std::env::temp_dir().join(format!("cofold_cli_{}_{}_{}", std::process::id(), tag, n));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn version_and_help() {
    let out = run(&["--version"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), "cofold-eval 0.2.0\n");

    let out = run(&[]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), TOP_HELP);
    assert!(stdout(&out).contains("compare"));

    let out = run(&["--help"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), TOP_HELP);

    let out = run(&["compare", "--help"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), COMPARE_HELP);
}

#[test]
fn compare_examples_markdown_output() {
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--group-by",
        "format",
        "--cdr-col",
        "cdr_h3_len",
        "--n-boot",
        "500",
    ]);
    assert_eq!(code(&out), 0, "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("## cofold-eval — paired benchmark report"));
    assert!(text.contains("| Paired targets | 117 |"));
    assert!(text.contains("| Only in A (5) |"));
    assert!(text.contains("| Only in B (2) |"));
    assert!(text.contains("Duplicate IDs | A: 0 · B: 1"));
    assert!(text.contains("### Breakdown by `format`"));
    assert!(text.contains("### Breakdown by CDR-H3 length (`cdr_h3_len`)"));
    assert!(text.contains("**Verdict:** **OpenDDE-v2** is significantly better than OFold-High"));
}

#[test]
fn compare_json_stdout_is_machine_readable() {
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--n-boot",
        "300",
        "--seed",
        "7",
        "--json",
    ]);
    assert_eq!(code(&out), 0, "stderr: {}", stderr(&out));
    let payload = json::parse(&stdout(&out)).unwrap();
    assert_eq!(
        payload.get("tool"),
        Some(&JsonValue::Str("cofold-eval".to_string()))
    );
    assert_eq!(
        payload.get("version"),
        Some(&JsonValue::Str("0.2.0".to_string()))
    );
    assert_eq!(
        payload.get("parameters").unwrap().get("seed"),
        Some(&JsonValue::Int(7))
    );
    assert_eq!(
        payload.get("targets").unwrap().get("paired"),
        Some(&JsonValue::Int(117))
    );
    let diff = payload.get("summary").unwrap().get("difference").unwrap();
    assert_eq!(
        diff.get("definition"),
        Some(&JsonValue::Str("model_a - model_b".to_string()))
    );
    let ci_low = diff.get("ci_low").unwrap();
    let mean = diff.get("mean").unwrap();
    let ci_high = diff.get("ci_high").unwrap();
    let f = |v: &JsonValue| match v {
        JsonValue::Float(x) => *x,
        other => panic!("expected float, got {:?}", other),
    };
    assert!(f(ci_low) <= f(mean) && f(mean) <= f(ci_high));
    assert_eq!(
        payload
            .get("models")
            .unwrap()
            .get("a")
            .unwrap()
            .get("label"),
        Some(&JsonValue::Str("OFold-High".to_string()))
    );
}

#[test]
fn compare_writes_svg_json_markdown_and_quiet() {
    let dir = temp_dir("out");
    let svg = dir.join("out").join("report.svg");
    let js = dir.join("out").join("report.json");
    let md = dir.join("out").join("report.md");
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--n-boot",
        "300",
        "--svg",
        svg.to_str().unwrap(),
        "--json-out",
        js.to_str().unwrap(),
        "--markdown-out",
        md.to_str().unwrap(),
        "--quiet",
    ]);
    assert_eq!(code(&out), 0, "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "");
    assert!(svg.exists() && js.exists() && md.exists());

    let svg_text = fs::read_to_string(&svg).unwrap();
    assert!(svg_text.starts_with("<svg "));
    assert!(svg_text.contains("OFold-High") && svg_text.contains("OpenDDE-v2"));
    assert!(!svg_text.contains("<script"));

    let payload = json::parse(&fs::read_to_string(&js).unwrap()).unwrap();
    assert_eq!(
        payload.get("targets").unwrap().get("paired"),
        Some(&JsonValue::Int(117))
    );
    assert!(fs::read_to_string(&md)
        .unwrap()
        .starts_with("## cofold-eval"));

    // Without --quiet and --json the Markdown report is printed and the SVG note appended.
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--n-boot",
        "50",
        "--svg",
        svg.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.contains("**Verdict:**"));
    assert!(text.contains(&format!("\n_SVG report written to `{}`_\n", svg.display())));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn examples_report_svg_is_committed_and_valid() {
    let svg_path = root().join("examples").join("report.svg");
    let content = fs::read_to_string(&svg_path).unwrap();
    assert!(content.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(content.ends_with("</svg>\n"));
    assert!(content.contains("OFold-High") && content.contains("OpenDDE-v2"));
}

#[test]
fn missing_file_exits_2() {
    let dir = temp_dir("missing");
    let out = run(&[
        "compare",
        dir.join("nope.csv").to_str().unwrap(),
        &example("OpenDDE-v2.csv"),
    ]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).to_lowercase().contains("error"));
    assert!(stderr(&out).contains("file not found"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_id_column_exits_2() {
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--id-col",
        "nope",
        "--n-boot",
        "50",
    ]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("not found"));
}

#[test]
fn unknown_group_column_exits_2() {
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--group-by",
        "nope",
        "--n-boot",
        "50",
    ]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("nope"));
}

#[test]
fn invalid_arguments_exit_2() {
    let a = example("OFold-High.csv");
    let b = example("OpenDDE-v2.csv");
    assert_eq!(code(&run(&["compare", &a, &b, "--n-boot", "0"])), 2);
    assert_eq!(code(&run(&["compare", &a, &b, "--cdr-bins", "abc"])), 2);
    assert_eq!(
        code(&run(&[
            "compare", &a, &b, "--alpha", "1.5", "--n-boot", "50"
        ])),
        2
    );

    let out = run(&["compare", &a, &b, "--n-boot", "x"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --n-boot: invalid int value: 'x'"));

    let out = run(&["compare", &a, &b, "--cdr-bins", "11,11"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("--cdr-bins edges must be distinct"));

    let out = run(&["compare", &a, &b, "--cdr-bins", ","]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("empty --cdr-bins value"));

    let out = run(&["compare", &a]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("the following arguments are required: model_b"));

    let out = run(&["compare"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("the following arguments are required: model_a, model_b"));

    let out = run(&["nope"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument COMMAND: invalid choice: 'nope' (choose from compare)"));

    let out = run(&["compare", &a, &b, "--bogus"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("unrecognized arguments: --bogus"));
    assert!(stderr(&out).starts_with(TOP_USAGE));
}

#[test]
fn too_few_pairs_exits_2() {
    let dir = temp_dir("few");
    let a = dir.join("a.csv");
    let b = dir.join("b.csv");
    fs::write(&a, "target_id,DockQ\nT1,0.5\nT2,0.6\n").unwrap();
    fs::write(&b, "target_id,DockQ\nT1,0.55\nT9,0.61\n").unwrap();
    let out = run(&["compare", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("at least 2 paired targets"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn output_write_error_exits_2() {
    let dir = temp_dir("write-err");
    let out = run(&[
        "compare",
        &example("OFold-High.csv"),
        &example("OpenDDE-v2.csv"),
        "--n-boot",
        "50",
        "--json-out",
        dir.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("cannot write output"));
    assert!(stderr(&out).contains("Is a directory"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn committed_example_artifacts_exist() {
    for name in [
        "examples/report.json",
        "examples/report.md",
        "examples/report.svg",
    ] {
        assert!(root().join(name).exists(), "{} missing", name);
    }
}
