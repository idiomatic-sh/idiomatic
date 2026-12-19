//! Native Rust CLI for verifying Ryo component replays, wrong-answer audits, and operator baselines.

use std::{
    env,
    io::{self, Write as _},
    process::ExitCode,
};

fn main() -> ExitCode {
    match ryo_replay::verify::run_cli(env::args_os()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            drop(writeln!(io::stderr(), "{message}"));
            ExitCode::FAILURE
        }
    }
}
