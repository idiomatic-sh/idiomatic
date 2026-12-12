//! The `sources` port's fake runs the port's contract.

use super::super::contract::check;
use super::SourcesFake;
use asymptote_values::domain::violations::types::RepoPath;

#[test]
fn succeeds() {
    let fake = SourcesFake {
        outside: [
            (RepoPath("out".into()), RepoPath("/elsewhere/secret".into())),
            (
                RepoPath("broken_out".into()),
                RepoPath("/elsewhere/missing".into()),
            ),
        ]
        .into(),
        ..SourcesFake::holding(&[
            ("src/a.rs", "fn a() {}\n"),
            ("../secret", "outside\n"),
            ("/etc/hosts", "127.0.0.1 localhost\n"),
            ("out", "outside\n"),
        ])
    };
    check(&fake);
}
