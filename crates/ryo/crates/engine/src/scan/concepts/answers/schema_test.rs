//! Unit tests for `answers::schema` subject admission and candidate deduplication helpers.

use super::schema::{RowAdmission, TypedCandidate, TypedWord, retain_candidates, subject_admitted};
use super::types::{AdmittedFiles, AnswerWordsInner, NodeOrigin, RowKeeping};
use crate::scan::constants::NULL_WORD;
use ryo_relations::FileId;
use ryo_table::{CellKind, CellWord, ColumnName, ColumnNumber, RowNumber, ShapeColumn};

#[test]
fn subject_admission_filters_files_and_admits_primitives() {
    let listed = [FileId::from(2_u32)];
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&listed),
            CellKind::File,
            CellWord::from(NULL_WORD),
            NodeOrigin::InCell,
        ),
        RowAdmission::Skipped
    );
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&listed),
            CellKind::File,
            CellWord::from(2_u64),
            NodeOrigin::InCell,
        ),
        RowAdmission::Admitted
    );
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&[]),
            CellKind::Number,
            CellWord::from(99_u64),
            NodeOrigin::InCell,
        ),
        RowAdmission::Admitted
    );
}

#[test]
fn retain_candidates_keeps_lexicographically_first_payload() {
    let cols = [
        ShapeColumn {
            name: ColumnName::from("subj".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("val".to_owned()),
            kind: CellKind::Number,
        },
    ];
    let dict = AnswerWordsInner::default();
    let rows = vec![
        TypedCandidate {
            row: RowNumber::from(0_u32),
            words: Box::new([TypedWord::from(1_u64), TypedWord::from(20_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(1_u32),
            words: Box::new([TypedWord::from(1_u64), TypedWord::from(5_u64)]),
        },
    ];
    let kept = retain_candidates(
        rows,
        RowKeeping::OnePerKey,
        ColumnNumber::from(0_u32),
        &[],
        &cols,
        &dict,
    );
    assert_eq!(kept.len(), 1_usize);
    assert_eq!(u64::from(kept[0].words[1]), 5_u64);
}

#[test]
fn retain_candidates_one_per_key_preserves_source_order() {
    let cols = [
        ShapeColumn {
            name: ColumnName::from("subj".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("val".to_owned()),
            kind: CellKind::Number,
        },
    ];
    let dict = AnswerWordsInner::default();
    let rows = vec![
        TypedCandidate {
            row: RowNumber::from(0_u32),
            words: Box::new([TypedWord::from(10_u64), TypedWord::from(50_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(1_u32),
            words: Box::new([TypedWord::from(2_u64), TypedWord::from(99_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(2_u32),
            words: Box::new([TypedWord::from(10_u64), TypedWord::from(12_u64)]),
        },
    ];
    let kept = retain_candidates(
        rows,
        RowKeeping::OnePerKey,
        ColumnNumber::from(0_u32),
        &[],
        &cols,
        &dict,
    );
    let [first, second] = kept.as_slice() else {
        panic!("expected 2 retained candidates, got {}", kept.len());
    };
    assert_eq!(
        first.words.as_ref(),
        &[TypedWord::from(10_u64), TypedWord::from(12_u64)]
    );
    assert_eq!(
        second.words.as_ref(),
        &[TypedWord::from(2_u64), TypedWord::from(99_u64)]
    );
}
