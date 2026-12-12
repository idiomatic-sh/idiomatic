//! The conformance row of the language contract: every relation the language answers `Reads` is shown by a fixture and written as expected, every one it answers `NotInThisLanguage` has no fixture with the construct in it and says why, every manifest relation it reads gives rows from a project fixture, and every kind of its trees is shown or marked unread.

/// Test support owned by this provider.
mod support;

fn main() -> Result<(), String> {
    if ryo_replay::list_conformance(std::env::args_os().skip(1), std::io::stdout())
        .map_err(|error| error.to_string())?
    {
        return Ok(());
    }
    if ryo_replay::selected_from_args(std::env::args_os().skip(1)) {
        return support::run("replay", support::ManifestDir(env!("CARGO_MANIFEST_DIR")));
    }
    assert_eq!(
        support::run(
            "conformance",
            support::ManifestDir(env!("CARGO_MANIFEST_DIR"))
        ),
        Ok(()),
        "conformance checks must pass"
    );
    Ok(())
}
