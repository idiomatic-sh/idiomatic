//! Unit tests for `SkippedDirectory::literal` and `ParseConfigurationIdentity::literal`.
use super::factory;
use super::interface::VocabularyServicePort;
use super::types::{
    FieldNames, ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory, WalkKinds,
    WalkVocabulary,
};
use crate::author::types::FixedNames;
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
};
use ryo_relations::table::types::NameText;

#[test]
fn literal_constructors_preserve_valid_utf8() {
    let skip = SkippedDirectory::literal(b"target");
    assert_eq!(
        <&str>::from(skip),
        "target",
        "SkippedDirectory literal preserves UTF-8"
    );
    let cfg = ParseConfigurationIdentity::literal(b"edition=2024");
    assert_eq!(
        <&str>::from(cfg),
        "edition=2024",
        "ParseConfigurationIdentity literal preserves UTF-8"
    );
    assert_eq!(
        char::from(SegmentSeparator::DOT),
        '.',
        "SegmentSeparator::DOT preserves dot char"
    );
    assert_eq!(
        char::from(SegmentSeparator::COLON),
        ':',
        "SegmentSeparator::COLON preserves colon char"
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

#[test]
fn projection_keeps_repeat_and_empty_slots_at_their_original_codes() {
    check(&factory::new(Off));
}

fn check(service: &impl VocabularyServicePort) {
    let language = LanguageName::from("sample".to_owned());
    let names = WalkVocabulary {
        grammar: Vec::new(),
        roots: vec!["Z".into()],
        node_kinds: 0_usize.into(),
        kinds: WalkKinds(vec![
            NameText::from("Z"),
            NameText::from("A"),
            NameText::from("Z"),
        ]),
        fields: FieldNames(vec![NameText::from(""), NameText::from("x")]),
        fixed: FixedNames(vec![NameText::from("keyword")]),
    };
    let exported = service.project(&language, names);
    assert_eq!(
        exported,
        KindVocabulary {
            grammar: Vec::new(),
            roots: vec![KindWord::from("Z".to_owned())],
            language,
            kinds: vec![
                KindWord::from("Z".to_owned()),
                KindWord::from("A".to_owned()),
                KindWord::from("Z".to_owned())
            ],
            fields: vec![
                FieldWord::from(String::new()),
                FieldWord::from("x".to_owned())
            ],
            fixed: vec![FixedName::from("keyword".to_owned())],
        },
        "projection must preserve all ordered slots"
    );
}
