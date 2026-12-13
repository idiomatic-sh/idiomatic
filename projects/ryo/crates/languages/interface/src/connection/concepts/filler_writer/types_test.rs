//! Unit tests for `FillerWriter` storage fields.

use super::types::FillerWriter;
use crate::connection::types::{FillerSentence, PartialRows};
use core::marker::PhantomData;
use ryo_relations::Missing;
use ryo_relations::syntax_error::SyntaxError;
use ryo_table::CellWord;

#[test]
fn filler_writer_storage_forwards_words_and_records_partial() {
    let mut seen = Vec::new();
    let mut partial = None;
    {
        let mut push = |words: &[CellWord]| {
            seen.push(
                words
                    .iter()
                    .map(|word| u64::from(*word))
                    .collect::<Vec<_>>(),
            );
        };
        let writer = FillerWriter::<SyntaxError, _> {
            push: &mut push,
            partial: &mut partial,
            relation: PhantomData,
        };
        assert!(
            writer.partial.is_none(),
            "fresh writer has no recorded partial evidence"
        );
        (writer.push)(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
        *writer.partial = Some(PartialRows {
            scope: ryo_relations::row_writer::types::ReportScope::Project,
            cause: FillerSentence::from("first".to_owned()),
            missing: Missing::Any,
        });
    }
    assert_eq!(
        seen,
        vec![vec![1_u64, 2_u64]],
        "push forwards row words through the static closure"
    );
    assert_eq!(
        partial,
        Some(PartialRows {
            scope: ryo_relations::row_writer::types::ReportScope::Project,
            cause: FillerSentence::from("first".to_owned()),
            missing: Missing::Any,
        }),
        "partial retains recorded evidence"
    );
}
