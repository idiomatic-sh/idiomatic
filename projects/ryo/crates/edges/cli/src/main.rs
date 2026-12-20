//! The ryo command line.
use instrumentation::Off;
#[cfg(target_os = "windows")]
use mimalloc::MiMalloc;
use ryo_cli::resources::{CliRunnerServicePort as _, CommandLine};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use std::io::Write as _;
use std::process::ExitCode;
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "openbsd"),
    not(target_os = "aix"),
    not(target_os = "android"),
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "powerpc64",
        target_arch = "riscv64"
    )
))]
use tikv_jemallocator::Jemalloc;

/// The allocator on Windows: mimalloc, as ruff and uv ship it.
#[cfg(target_os = "windows")]
#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

/// The allocator wherever jemalloc builds: jemalloc, as ruff and uv ship it.
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "openbsd"),
    not(target_os = "aix"),
    not(target_os = "android"),
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "powerpc64",
        target_arch = "riscv64"
    )
))]
#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

fn main() -> ExitCode {
    let Ok(directory) = std::env::current_dir() else {
        drop(writeln!(
            std::io::stderr(),
            "cannot determine the working directory"
        ));
        return ExitCode::FAILURE;
    };
    let Ok(start) = directory.into_os_string().into_string() else {
        drop(writeln!(
            std::io::stderr(),
            "the working directory is not valid UTF-8"
        ));
        return ExitCode::FAILURE;
    };
    let machine = match std::thread::available_parallelism() {
        Ok(workers) => ryo_table::table::types::Count::from(workers.get()).ordinal(),
        Err(_) => 1_u32,
    };
    let runner = ryo_cli::factory::new(RootPath::from(start), QueryWorkers::from(machine), Off);
    runner.run(CommandLine(std::env::args_os().collect()))
}
