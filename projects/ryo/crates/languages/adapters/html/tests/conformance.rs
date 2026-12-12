//! Conformance integration test: verifies all 12 catalog relations against `expected.rs`,
//! full catalog coverage, and every pinned HTML fixture file.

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
