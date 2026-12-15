//! The ryo command line.

/// The allocator on Windows: mimalloc, as ruff and uv ship it.
#[cfg(target_os = "windows")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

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
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

use ryo_cli::resources::CliRunnerServicePort as _;

fn main() -> std::process::ExitCode {
    let start = std::env::current_dir().map_or_else(
        |_| ".".to_owned(),
        |directory| {
            directory
                .into_os_string()
                .into_string()
                .unwrap_or_else(|_| ".".to_owned())
        },
    );
    let machine = match std::thread::available_parallelism() {
        Ok(workers) => u32::try_from(workers.get()).unwrap_or(u32::MAX),
        Err(_) => 1_u32,
    };
    let runner = ryo_cli::factory::new(
        ryo_language::RootPath::from(start),
        ryo_query::WorkerCount::from(machine),
        instrumentation::Off,
    );
    runner.run(ryo_cli::resources::CommandLine(
        std::env::args_os().collect(),
    ))
}
