//! The output retains row count and first partial report independently.
use super::types::FillResult;
use crate::connection::types::PartialOrigin;
use crate::connection::types::{FactAnswer, FillerSentence, PartialRows};
use instrumentation::CountAmount;
use ryo_relations::row_writer::types::Missing;

#[test]
fn partial_preserves_written_row_count() {
    let partial = PartialRows {
        origin: PartialOrigin::Unspecified,
        cause: FillerSentence::from("first".to_owned()),
        missing: Missing::Any,
    };
    let result = FillResult {
        answer: FactAnswer::Partial(partial.clone()),
        rows: CountAmount::from(2_u64),
    };
    assert_eq!(result.answer, FactAnswer::Partial(partial));
    assert_eq!(u64::from(result.rows), 2);
}
