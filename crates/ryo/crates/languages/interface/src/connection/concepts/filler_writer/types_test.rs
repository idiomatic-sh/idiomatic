//! Unit tests for `FillerWriter` storage helpers.

use super::types::{create_writer, push_words, record_partial};
use crate::connection::types::{FillerSentence, PartialRows};
use ryo_relations::Missing;
use ryo_relations::syntax_error::SyntaxError;
use ryo_table::CellWord;

#[test]
fn filler_writer_helpers_forward_words_and_keep_first_partial() {
    let mut seen_widths = Vec::new();
    let mut partial = None;
    {
        let mut push = |words: &[CellWord]| {
            seen_widths.push(words.len());
        };
        let mut writer = create_writer::<SyntaxError>(&mut push, &mut partial);
        push_words(&mut writer, &[CellWord::from(1_u64), CellWord::from(2_u64)]);
        record_partial(
            &mut writer,
            PartialRows {
                cause: FillerSentence::from("first".to_owned()),
                missing: Missing::Any,
            },
        );
        record_partial(
            &mut writer,
            PartialRows {
                cause: FillerSentence::from("second".to_owned()),
                missing: Missing::Any,
            },
        );
    }
    assert_eq!(seen_widths, vec![2_usize], "push_words forwards word slice");
    assert_eq!(
        partial,
        Some(PartialRows {
            cause: FillerSentence::from("first".to_owned()),
            missing: Missing::Any,
        }),
        "record_partial preserves first partial evidence"
    );
}
