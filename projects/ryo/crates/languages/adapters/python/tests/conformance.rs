//! The conformance row of the language contract: every relation Python answers is shown by a
//! fixture and written as expected, every manifest relation emits rows from project fixtures,
//! `indent-region` is declared and filled, and public settings/registration entry points hold.

/// Test support owned by this provider.
mod support;

fn main() -> std::io::Result<()> {
    if ryo_replay::list_conformance(std::env::args_os().skip(1), std::io::stdout())? {
        return Ok(());
    }
    if ryo_replay::selected_from_args(std::env::args_os().skip(1)) {
        support::run("replay", None, env!("CARGO_MANIFEST_DIR"));
        return Ok(());
    }
    let language = support::contract::FixtureLanguage::linked(support::contract::QuietKit);
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    if let Ok(language) = language {
        support::run("conformance", Some(&language), env!("CARGO_MANIFEST_DIR"));
    }
    Ok(())
}
