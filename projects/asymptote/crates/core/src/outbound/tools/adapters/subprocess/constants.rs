//! What a tool's process is given and held to.

use std::time::Duration;

/// Why an empty command could not start.
pub(super) const EMPTY: &str = "the command is empty";

/// Why a batch slot never recorded a completion.
pub(super) const INCOMPLETE_BATCH_SLOT: &str = "batch slot did not complete";

/// How often a running child is looked at.
pub(super) const POLL: Duration = Duration::from_millis(10);

/// The most a tool may write to one stream: one byte past it shows the overflow.
pub(super) const MAX_OUTPUT: u64 = 1 << 30;

/// Variables no tool sees. A tool inherits asymptote's environment, which asymptote never reads, so `PATH`, `HOME`
/// and the toolchains' homes reach it; these would instead change what it reports, so a laptop and CI disagree about one
/// commit, or swap the gate's own program. Cargo's own and a pinned toolchain go too: a tool runs the toolchain the
/// repository selects.
pub(super) const REMOVED: [&str; 14] = [
    "CARGO",
    "CARGO_BUILD_RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CLICOLOR_FORCE",
    "CLIPPY_CONF_DIR",
    "FORCE_COLOR",
    "RUFF_CONFIG",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTDOCFLAGS",
    "RUSTFLAGS",
    "RUSTFMT",
    "RUSTUP_TOOLCHAIN",
];

/// Variables every tool gets: machine-readable output with no escape sequences, in a locale that never reorders or
/// translates a message asymptote keys on.
pub(super) const SET: [(&str, &str); 3] = [("LANG", "C"), ("LC_ALL", "C"), ("NO_COLOR", "1")];

/// The variable that lists the directories a program is found in.
#[cfg(windows)]
pub(super) const PATH: &str = "PATH";

/// The extensions Windows runs a program by, in the order its default `PATHEXT` lists them.
#[cfg(windows)]
pub(super) const EXTENSIONS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

/// Cargo environment overrides take precedence over user or workspace configuration files.
pub(super) const CARGO_TARGETS: [&str; 2] = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"];
/// Cargo's separate intermediate build directory can also be configured outside the checkout.
pub(super) const CARGO_INTERMEDIATES: &str = "CARGO_BUILD_BUILD_DIR";
/// Keep intermediate build files separate from final artifacts in the private output directory.
pub(super) const INTERMEDIATES: &str = "intermediate";

/// Tracing target for live tool execution progress events.
pub(super) const PROGRESS_TARGET: &str = "progress";
/// Phase value when a tool starts running.
pub(super) const PHASE_START: &str = "start";
/// Phase value when a tool finishes running.
pub(super) const PHASE_DONE: &str = "done";
/// Completion status word for exit code 0.
pub(super) const STATUS_OK: &str = "ok";
/// Completion status word for a timed-out tool.
pub(super) const STATUS_TIMED_OUT: &str = "timed out";
/// Completion status word for a signalled tool.
pub(super) const STATUS_SIGNALLED: &str = "signalled";
/// Completion status word for an unstartable tool.
pub(super) const STATUS_UNSTARTABLE: &str = "unstartable";
