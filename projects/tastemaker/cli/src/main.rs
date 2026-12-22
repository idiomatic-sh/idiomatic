//! The Tastemaker command line.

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

fn main() -> std::process::ExitCode {
    // The edge reads where it runs and what binary it is: the start of the search for a workspace, and the stamp a plan,
    // a verdict and a proof are kept under, so one build never serves another's. The stamp hashes the executable's
    // bytes; an executable that cannot be read is a build of its own for this process alone.
    let start = std::env::current_dir()
        .map(|directory| directory.display().to_string())
        .unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let version =
        tastemaker_values::domain::packages::types::VersionText(env!("CARGO_PKG_VERSION").into());
    let build = std::env::current_exe()
        .and_then(std::fs::File::open)
        .and_then(|mut file| {
            tastemaker_values::domain::settings::service::build(
                &version,
                &mut tastemaker_values::domain::settings::types::Executable(&mut file),
            )
        })
        .unwrap_or_else(|_| {
            tastemaker_values::domain::settings::service::unread(
                &version,
                tastemaker_values::domain::settings::types::ProcessStart {
                    id: tastemaker_values::domain::settings::types::ProcessId(std::process::id()),
                    started: tastemaker_values::domain::settings::types::StartedAt(now),
                },
            )
        });
    std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .stack_size(COMMAND_STACK_BYTES)
            .spawn_scoped(scope, || tastemaker_cli::resources::run(&start, &build.0));
        match spawned {
            Ok(handle) => match handle.join() {
                Ok(code) => code,
                Err(_panic) => std::process::ExitCode::FAILURE,
            },
            Err(_spawn) => std::process::ExitCode::FAILURE,
        }
    })
}

/// The stack each command runs on: Windows gives the main thread only 1 MiB, which inline ryo
/// evaluation during `scaffold` or single-worker runs overflows in unoptimized builds. Only
/// touched pages use memory.
const COMMAND_STACK_BYTES: usize = 64 * 1024 * 1024;
