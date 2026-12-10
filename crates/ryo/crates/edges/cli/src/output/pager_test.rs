//! Proves which pager a long terminal answer goes through, and when it goes straight to stdout.

use super::{PagerCommand, spawned};

/// The default terminal pager is `less -FRX`.
#[test]
fn pager_succeeds_with_less_by_default() {
    let command = PagerCommand::default_less().command();
    let program = command.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(program, "less", "default pager executable is less");
    assert_eq!(args, vec!["-FRX".to_owned()], "default pager args are -FRX");
}

/// A pager whose program is not installed falls back to stdout (`Ok(None)`).
#[test]
fn spawned_succeeds_with_none_when_the_program_is_missing() {
    let missing = std::process::Command::new("no-such-pager-anywhere");
    assert!(
        matches!(spawned(missing), Ok(None)),
        "missing pager executable returns Ok(None) for stdout fallback"
    );
}

/// A non-executable path propagates a spawn error rather than falling back silently.
#[test]
fn spawned_propagates_non_not_found_error() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let command = std::process::Command::new(dir.path());
    let result = spawned(command);
    assert!(
        result.is_err(),
        "attempting to spawn a directory propagates an I/O error"
    );
}
