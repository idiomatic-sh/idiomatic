//! Proves which pager a long terminal answer goes through, and when it goes straight to stdout.

use super::{PagerCommand, spawned};

/// The default terminal pager is `less -FRX` when `PAGER` is unset.
#[test]
fn pager_succeeds_with_less_by_default() {
    let configured = PagerCommand::from_var(None).expect("unset PAGER selects less -FRX");
    let command = configured.command();
    let program = command.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(program, "less", "default pager executable is less");
    assert_eq!(args, vec!["-FRX".to_owned()], "default pager args are -FRX");
}

/// Empty `PAGER`, whitespace-only `PAGER`, and `PAGER=cat` disable paging; custom commands split on whitespace.
#[test]
fn pager_honors_env_variable_overrides() {
    assert_eq!(
        PagerCommand::from_var(Some(std::ffi::OsString::from(""))),
        None,
        "empty PAGER disables paging"
    );
    assert_eq!(
        PagerCommand::from_var(Some(std::ffi::OsString::from("   \t "))),
        None,
        "whitespace PAGER disables paging"
    );
    assert_eq!(
        PagerCommand::from_var(Some(std::ffi::OsString::from("cat"))),
        None,
        "PAGER=cat disables paging"
    );
    let custom = PagerCommand::from_var(Some(std::ffi::OsString::from(
        "less -R --quit-if-one-screen",
    )))
    .expect("custom PAGER parses");
    let command = custom.command();
    assert_eq!(command.get_program().to_string_lossy(), "less");
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        vec!["-R".to_owned(), "--quit-if-one-screen".to_owned()]
    );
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
    let error =
        spawned(command).expect_err("attempting to spawn a directory propagates an I/O error");
    assert_ne!(
        error.kind(),
        std::io::ErrorKind::NotFound,
        "spawning a directory must fail with a non-NotFound I/O error"
    );
}
