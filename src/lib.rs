//! cofold-eval — paired statistical validation for antibody-antigen co-folding benchmarks.
//!
//! Pure Rust (v0.2.0): zero dependencies, single static binary. Reproduces the Python v0.1.0
//! statistics, bootstrap (CPython-compatible Mersenne Twister), Markdown/JSON/SVG reports.

pub mod analysis;
pub mod cli;
pub mod data;
pub mod helptext;
pub mod json;
pub mod pyutil;
pub mod report;
pub mod stats;
pub mod svg;
pub mod vals;

/// Crate version (kept in sync with `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// CLI tool name used in help, reports and error messages.
pub const TOOL_NAME: &str = "cofold-eval";
