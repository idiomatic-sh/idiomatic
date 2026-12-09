//! Unit tests for `FillerWriter` storage helpers.

use super::types::{PartialState, create_writer, partial_state, push_words, record_partial};
use crate::connection::types::{FillerSentence, PartialRows};
use ryo_relations::Missing;
use ryo_relations::syntax_error::SyntaxError;
use ryo_table::CellWord;

#[test]
fn filler_writer_helpers_forward_words_and_keep_first_partial() {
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
        let mut writer = create_writer::<SyntaxError, _>(&mut push, &mut partial);
        assert_eq!(
            partial_state(&writer),
            PartialState::Empty,
            "fresh writer has no recorded partial evidence"
        );
        push_words(&mut writer, &[CellWord::from(1_u64), CellWord::from(2_u64)]);
        record_partial(
            &mut writer,
            PartialRows {
                cause: FillerSentence::from("first".to_owned()),
                missing: Missing::Any,
            },
        );
        assert_eq!(
            partial_state(&writer),
            PartialState::Recorded,
            "partial_state reports Recorded immediately after first partial"
        );
        record_partial(
            &mut writer,
            PartialRows {
                cause: FillerSentence::from("second".to_owned()),
                missing: Missing::Any,
            },
        );
    }
    assert_eq!(
        seen,
        vec![vec![1_u64, 2_u64]],
        "push_words forwards row words through the static closure"
    );
    assert_eq!(
        partial,
        Some(PartialRows {
            cause: FillerSentence::from("first".to_owned()),
            missing: Missing::Any,
        }),
        "record_partial preserves first partial evidence"
    );
}
