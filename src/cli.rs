//! Command line interface for cofold-eval.

use std::io::Write;
use std::path::Path;

use crate::analysis::{compare_files, CompareOptions};
use crate::helptext::{COMPARE_HELP, COMPARE_USAGE, TOP_HELP, TOP_USAGE};
use crate::json;
use crate::pyutil::{py_float_parse, py_int_parse, py_os_error, py_repr_str, py_strip};
use crate::report::render_markdown;
use crate::svg::render_report_svg;
use crate::{TOOL_NAME, VERSION};

pub const EXIT_OK: u8 = 0;
pub const EXIT_ERROR: u8 = 2;

fn top_error(msg: &str) -> u8 {
    eprintln!("{}", TOP_USAGE);
    eprintln!("{}: error: {}", TOOL_NAME, msg);
    EXIT_ERROR
}

fn compare_error(msg: &str) -> u8 {
    eprintln!("{}", COMPARE_USAGE);
    eprintln!("{} compare: error: {}", TOOL_NAME, msg);
    EXIT_ERROR
}

fn looks_like_option(token: &str) -> bool {
    if !token.starts_with('-') || token == "-" {
        return false;
    }
    let body = &token[1..];
    let negative_number = {
        if let Some(rest) = body.strip_prefix('.') {
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
        } else if let Some((int_part, frac)) = body.split_once('.') {
            !int_part.is_empty()
                && int_part.chars().all(|c| c.is_ascii_digit())
                && !frac.is_empty()
                && frac.chars().all(|c| c.is_ascii_digit())
        } else {
            !body.is_empty() && body.chars().all(|c| c.is_ascii_digit())
        }
    };
    !negative_number
}

fn split_opt(token: &str) -> (String, Option<String>) {
    if token.starts_with("--") {
        if let Some((name, value)) = token.split_once('=') {
            return (name.to_string(), Some(value.to_string()));
        }
    }
    (token.to_string(), None)
}

fn take_value(
    inline: Option<String>,
    args: &[String],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v);
    }
    if *index + 1 >= args.len() {
        return Err("expected one argument".to_string());
    }
    let next = &args[*index + 1];
    if looks_like_option(next) {
        return Err("expected one argument".to_string());
    }
    *index += 1;
    Ok(next.clone())
}

fn parse_cdr_bins(text: &str) -> Result<Vec<f64>, String> {
    let parts: Vec<&str> = text
        .split(',')
        .map(py_strip)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("empty --cdr-bins value".to_string());
    }
    let mut edges: Vec<f64> = Vec::with_capacity(parts.len());
    for part in parts {
        match py_float_parse(part) {
            Some(v) => edges.push(v),
            None => {
                return Err(format!(
                    "invalid number in --cdr-bins: could not convert string to float: {}",
                    py_repr_str(part)
                ))
            }
        }
    }
    edges.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    for w in edges.windows(2) {
        if w[0] == w[1] {
            return Err("--cdr-bins edges must be distinct".to_string());
        }
    }
    Ok(edges)
}

struct CompareArgs {
    model_a: String,
    model_b: String,
    opts: CompareOptions,
    json_stdout: bool,
    json_out: Option<String>,
    svg: Option<String>,
    markdown_out: Option<String>,
    quiet: bool,
}

enum Parsed {
    Exit(u8),
    Compare(Box<CompareArgs>),
}

fn parse_compare(args: &[String]) -> Parsed {
    let mut positionals: Vec<String> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut opts = CompareOptions::default();
    let mut group_by: Vec<String> = Vec::new();
    let mut json_stdout = false;
    let mut json_out: Option<String> = None;
    let mut svg: Option<String> = None;
    let mut markdown_out: Option<String> = None;
    let mut quiet = false;
    let mut i = 0usize;
    while i < args.len() {
        let token = &args[i];
        if token == "-h" || token == "--help" {
            print!("{}", COMPARE_HELP);
            return Parsed::Exit(EXIT_OK);
        }
        let (name, inline) = split_opt(token);
        match name.as_str() {
            "--json" => json_stdout = true,
            "--quiet" => quiet = true,
            "--id-col" | "--score-col" | "--label-a" | "--label-b" | "--group-by" | "--cdr-col"
            | "--cdr-bins" | "--n-boot" | "--seed" | "--alpha" | "--json-out" | "--svg"
            | "--markdown-out" => {
                let value = match take_value(inline, args, &mut i) {
                    Ok(v) => v,
                    Err(msg) => {
                        return Parsed::Exit(compare_error(&format!("argument {}: {}", name, msg)))
                    }
                };
                match name.as_str() {
                    "--id-col" => opts.id_col = Some(value),
                    "--score-col" => opts.score_col = Some(value),
                    "--label-a" => opts.label_a = Some(value),
                    "--label-b" => opts.label_b = Some(value),
                    "--group-by" => group_by.push(value),
                    "--cdr-col" => opts.cdr_col = Some(value),
                    "--cdr-bins" => match parse_cdr_bins(&value) {
                        Ok(v) => opts.cdr_bins = v,
                        Err(msg) => {
                            return Parsed::Exit(compare_error(&format!(
                                "argument --cdr-bins: {}",
                                msg
                            )))
                        }
                    },
                    "--n-boot" => match py_int_parse(&value) {
                        Some(v) => opts.n_boot = v,
                        None => {
                            return Parsed::Exit(compare_error(&format!(
                                "argument --n-boot: invalid int value: {}",
                                py_repr_str(&value)
                            )))
                        }
                    },
                    "--seed" => match py_int_parse(&value) {
                        Some(v) => opts.seed = v,
                        None => {
                            return Parsed::Exit(compare_error(&format!(
                                "argument --seed: invalid int value: {}",
                                py_repr_str(&value)
                            )))
                        }
                    },
                    "--alpha" => match py_float_parse(&value) {
                        Some(v) => opts.alpha = v,
                        None => {
                            return Parsed::Exit(compare_error(&format!(
                                "argument --alpha: invalid float value: {}",
                                py_repr_str(&value)
                            )))
                        }
                    },
                    "--json-out" => json_out = Some(value),
                    "--svg" => svg = Some(value),
                    "--markdown-out" => markdown_out = Some(value),
                    _ => unreachable!(),
                }
            }
            _ if token.starts_with('-') && token != "-" => extras.push(token.clone()),
            _ => {
                if positionals.len() < 2 {
                    positionals.push(token.clone());
                } else {
                    extras.push(token.clone());
                }
            }
        }
        i += 1;
    }
    let mut missing: Vec<&str> = Vec::new();
    if positionals.is_empty() {
        missing.push("model_a");
    }
    if positionals.len() < 2 {
        missing.push("model_b");
    }
    if !missing.is_empty() {
        return Parsed::Exit(compare_error(&format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    if !extras.is_empty() {
        return Parsed::Exit(top_error(&format!(
            "unrecognized arguments: {}",
            extras.join(" ")
        )));
    }
    let mut group_cols: Vec<String> = Vec::new();
    for value in &group_by {
        for part in value.split(',') {
            let trimmed = py_strip(part);
            if !trimmed.is_empty() {
                group_cols.push(trimmed.to_string());
            }
        }
    }
    opts.group_cols = group_cols;
    Parsed::Compare(Box::new(CompareArgs {
        model_a: positionals[0].clone(),
        model_b: positionals[1].clone(),
        opts,
        json_stdout,
        json_out,
        svg,
        markdown_out,
        quiet,
    }))
}

fn write_text(path: &str, text: &str) -> Result<(), String> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| py_os_error(&err, path))?;
        }
    }
    std::fs::write(p, text.as_bytes()).map_err(|err| py_os_error(&err, path))
}

fn run_compare(args: &CompareArgs) -> u8 {
    let result = match compare_files(&args.model_a, &args.model_b, &args.opts) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("{}: error: {}", TOOL_NAME, err);
            return EXIT_ERROR;
        }
    };

    let json_text = format!("{}\n", json::dump_pretty(&result));
    let markdown_text = render_markdown(&result, None);

    if let Some(path) = &args.json_out {
        if let Err(err) = write_text(path, &json_text) {
            eprintln!("{}: error: cannot write output: {}", TOOL_NAME, err);
            return EXIT_ERROR;
        }
    }
    if let Some(path) = &args.svg {
        if let Err(err) = write_text(path, &render_report_svg(&result)) {
            eprintln!("{}: error: cannot write output: {}", TOOL_NAME, err);
            return EXIT_ERROR;
        }
    }
    if let Some(path) = &args.markdown_out {
        if let Err(err) = write_text(path, &markdown_text) {
            eprintln!("{}: error: cannot write output: {}", TOOL_NAME, err);
            return EXIT_ERROR;
        }
    }

    let mut stdout = std::io::stdout().lock();
    if args.json_stdout {
        let _ = stdout.write_all(json_text.as_bytes());
    } else if !args.quiet {
        let _ = stdout.write_all(markdown_text.as_bytes());
        if let Some(path) = &args.svg {
            let _ = stdout.write_all(format!("\n_SVG report written to `{}`_\n", path).as_bytes());
        }
    }
    EXIT_OK
}

/// Run the CLI with the argument vector (without argv[0]) and return the exit code.
pub fn main(args: &[String]) -> u8 {
    if args.is_empty() {
        print!("{}", TOP_HELP);
        return EXIT_OK;
    }
    let token = &args[0];
    if token == "-h" || token == "--help" {
        print!("{}", TOP_HELP);
        return EXIT_OK;
    }
    if token == "--version" {
        println!("{} {}", TOOL_NAME, VERSION);
        return EXIT_OK;
    }
    if token.starts_with('-') && token != "-" {
        return top_error(&format!("unrecognized arguments: {}", token));
    }
    match token.as_str() {
        "compare" => match parse_compare(&args[1..]) {
            Parsed::Exit(code) => code,
            Parsed::Compare(compare_args) => run_compare(&compare_args),
        },
        other => top_error(&format!(
            "argument COMMAND: invalid choice: {} (choose from compare)",
            py_repr_str(other)
        )),
    }
}
