use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(cofold_eval::cli::main(
        &std::env::args().skip(1).collect::<Vec<_>>(),
    ))
}
