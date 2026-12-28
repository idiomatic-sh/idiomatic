//! Unit tests for vocabulary value types and literal constructors.

use super::types::{
    KindRange, ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory, WalkVocabulary,
};
use crate::{GrammarClosure, KindBits};

#[test]
fn vocabulary_wrappers_round_trip() {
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
fn walk_vocabulary_builds_grammar_closure_rows() {
    let lexical = KindRange {
        start: KindBits(10),
        end: KindBits(13),
    };
    let row = WalkVocabulary::build_closure_row(
        KindBits(1),
        &[2_u16, 3_u16],
        &[2_u16, 3_u16, 4_u16],
        KindBits,
        lexical,
    );
    assert_eq!(
        row,
        GrammarClosure {
            root: 1,
            children: vec![2, 3, 10, 11, 12],
            descendants: vec![2, 3, 4, 10, 11, 12],
        }
    );
    let leaf = WalkVocabulary::build_leaf_closure_row(KindBits(5), lexical);
    assert_eq!(
        leaf,
        GrammarClosure {
            root: 5,
            children: vec![10, 11, 12],
            descendants: vec![10, 11, 12],
        }
    );
}
