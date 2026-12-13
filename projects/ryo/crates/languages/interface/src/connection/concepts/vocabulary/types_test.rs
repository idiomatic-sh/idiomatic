//! Unit tests for vocabulary value types and literal constructors.

use super::types::{
    DeclaredColumn, FieldNames, FieldSlots, LanguageBuild, LinkedName, ParseConfigurationIdentity,
    SegmentSeparator, SkippedDirectory, Spelling, WordForm,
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

    let cfg = ParseConfigurationIdentity::literal(b"edition=2024");
    assert_eq!(
        <&str>::from(cfg),
        "edition=2024",
        "ParseConfigurationIdentity literal preserves UTF-8"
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

#[test]
#[should_panic(expected = "SkippedDirectory::literal requires valid UTF-8 bytes")]
fn skipped_directory_literal_rejects_invalid_utf8() {
    let _invalid = SkippedDirectory::literal(&[0xff_u8]);
}

#[test]
#[should_panic(expected = "ParseConfigurationIdentity::literal requires valid UTF-8 bytes")]
fn parse_configuration_identity_literal_rejects_invalid_utf8() {
    let _invalid = ParseConfigurationIdentity::literal(&[0xff_u8]);
}

fn names<const N: usize>(entries: [(u16, &'static str); N]) -> FieldNames {
    entries
        .into_iter()
        .map(|(code, name)| {
            (
                ryo_tree::FieldCode::from(code),
                ryo_table::NameText::from(name),
            )
        })
        .collect::<FieldSlots<2>>()
        .into_names()
}

#[test]
fn field_codes_define_vocabulary_order() {
    let fields = names([(1, "child"), (0, "none")]);
    assert_eq!(
        fields.0,
        [
            ryo_table::NameText::from("none"),
            ryo_table::NameText::from("child")
        ]
    );
}

#[test]
#[should_panic(expected = "field codes must be dense and unique")]
fn duplicate_field_code_cannot_overwrite_a_name() {
    drop(names([(0, "none"), (0, "child")]));
}

#[test]
#[should_panic(expected = "field codes must be dense and unique")]
fn out_of_range_field_code_cannot_shift_names() {
    drop(names([(0, "none"), (2, "child")]));
}

#[test]
#[should_panic(expected = "field codes must be dense and unique")]
fn missing_field_code_cannot_shorten_the_vocabulary() {
    drop(names([(0, "none")]));
}
