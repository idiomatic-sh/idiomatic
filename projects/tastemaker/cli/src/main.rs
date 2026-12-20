//! The Tastemaker command line.
use std::io::Write as _;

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
    let directory = match std::env::current_dir() {
        Ok(directory) => directory,
        Err(error) => {
            // Help and version do not need a workspace.
            if let Err(usage) = tastemaker_cli::resources::command().try_get_matches()
                && !usage.use_stderr()
                && usage.print().is_ok()
            {
                return std::process::ExitCode::SUCCESS;
            }
            drop(writeln!(
                std::io::stderr(),
                "cannot determine the working directory: {error}"
            ));
            return std::process::ExitCode::from(2);
        }
    };
    // A non-UTF-8 directory is still accessible as ".". This refers to the
    // exact directory without replacing bytes in its absolute path.
    let start = directory.to_str().unwrap_or(".");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let version =
        tastemaker_values::domain::packages::types::VersionText(env!("CARGO_PKG_VERSION").into());
    let build = match std::env::current_exe()
        .and_then(std::fs::File::open)
        .and_then(|mut file| {
            tastemaker_values::domain::settings::service::build(
                &version,
                &mut tastemaker_values::domain::settings::types::Executable(&mut file),
            )
        }) {
        Ok(stamp) => stamp,
        Err(_) => tastemaker_values::domain::settings::service::unread(
            &version,
            tastemaker_values::domain::settings::types::ProcessStart {
                id: tastemaker_values::domain::settings::types::ProcessId(std::process::id()),
                started: tastemaker_values::domain::settings::types::StartedAt(now),
            },
        ),
    };
    tastemaker_cli::resources::run(start, &build.0)
}
