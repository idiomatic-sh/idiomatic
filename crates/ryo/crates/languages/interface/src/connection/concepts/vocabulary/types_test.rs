//! Unit tests for vocabulary value types and literal constructors.

use super::types::{
    DeclaredColumn, LanguageBuild, LinkedName, ParseConfigurationIdentity, SegmentSeparator,
    SkippedDirectory, Spelling, WordForm,
};

#[test]
fn vocabulary_wrappers_round_trip() {
    let build = LanguageBuild::from("1.2.3".to_owned());
    assert_eq!(build.as_ref(), "1.2.3", "LanguageBuild borrows string");
    assert_eq!(
        String::from(build),
        "1.2.3",
        "LanguageBuild converts into String"
    );

    let linked = LinkedName::from("alpha 1.2.3".to_owned());
    assert_eq!(linked.as_ref(), "alpha 1.2.3", "LinkedName borrows string");
    assert_eq!(
        String::from(linked),
        "alpha 1.2.3",
        "LinkedName converts into String"
    );

    let skip = SkippedDirectory::literal(b"target");
    assert_eq!(
        <&str>::from(skip),
        "target",
        "SkippedDirectory literal preserves UTF-8"
    );
    assert_eq!(
        <&str>::from(SkippedDirectory::from("vendor")),
        "vendor",
        "SkippedDirectory from str round-trips"
    );
    assert_eq!(
        <&str>::from(SkippedDirectory::literal(&[0xff_u8])),
        "",
        "invalid UTF-8 literal falls back to empty"
    );

    let cfg = ParseConfigurationIdentity::literal(b"edition=2024");
    assert_eq!(
        <&str>::from(cfg),
        "edition=2024",
        "ParseConfigurationIdentity literal preserves UTF-8"
    );
    assert_eq!(
        <&str>::from(ParseConfigurationIdentity::literal(&[0xff_u8])),
        "",
        "invalid UTF-8 config falls back to empty"
    );

    let sep = SegmentSeparator::from(':');
    assert_eq!(char::from(sep), ':', "SegmentSeparator round-trips char");

    let whole = DeclaredColumn {
        relation: ryo_relations::catalog::service::name_ref_literal(b"defines"),
        column: ryo_relations::catalog::service::name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    };
    let qualified = DeclaredColumn {
        relation: ryo_relations::catalog::service::name_ref_literal(b"reference"),
        column: ryo_relations::catalog::service::name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(sep),
    };
    assert_eq!(
        whole.spelling,
        Spelling::Whole,
        "Spelling::Whole constructs"
    );
    assert_eq!(
        qualified.spelling,
        Spelling::LastSegment(SegmentSeparator::from(':')),
        "Spelling::LastSegment retains separator"
    );
    assert_ne!(
        WordForm::Identifier,
        WordForm::NotIdentifier,
        "WordForm variants are distinct"
    );
}
