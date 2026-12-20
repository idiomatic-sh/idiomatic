//! The ryo command line.
use instrumentation::Off;
#[cfg(target_os = "windows")]
use mimalloc::MiMalloc;
use ryo_cli::resources::{CliRunnerServicePort as _, CommandLine};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use ryo_table::table::types::TableOrdinal;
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
    let directory = match std::env::current_dir() {
        Ok(directory) => directory,
        Err(error) => {
            // Help and version do not need a workspace.
            if let Err(usage) = ryo_cli::resources::command().try_get_matches()
                && !usage.use_stderr()
                && usage.print().is_ok()
            {
                return ExitCode::SUCCESS;
            }
            drop(writeln!(
                std::io::stderr(),
                "cannot determine the working directory: {error}"
            ));
            return ExitCode::from(2);
        }
    };
    // A non-UTF-8 directory is still accessible as ".". This refers to the
    // exact directory without replacing bytes in its absolute path.
    let start = directory.to_str().unwrap_or(".");
    let machine = match std::thread::available_parallelism() {
        Ok(workers) => TableOrdinal::from_index(workers.get()).0,
        Err(_) => 1_u32,
    };
    let runner = ryo_cli::factory::new(
        RootPath::from(start.to_owned()),
        QueryWorkers::from(machine),
        Off,
    );
    runner.run(CommandLine(std::env::args_os().collect()))
}
