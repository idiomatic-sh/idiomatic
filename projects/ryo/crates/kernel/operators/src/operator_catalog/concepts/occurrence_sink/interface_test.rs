//! An interval uses absolute offsets and does not overwrite the input prefix.
use super::interface::{OccurrenceSinkService, OccurrenceSinkServicePort as _};
use super::types::{FollowingByte, OccurrenceRow, SourceInterval};
use crate::operands::types::OptionalColumn::Unwritten;
use crate::operator_catalog::types::{OperatorName, SourceMatchesArguments};
use instrumentation::Off;
use regex::bytes::Regex;
use ryo_table::table::types::CellWord;

#[test]
fn the_same_row_prefix_survives_multiple_matches_at_nonzero_offsets() {
    let mut work = crate::test_operations::workload(OperatorName::SourceMatches, 1, Off).unwrap();
    let args = SourceMatchesArguments {
        from: 0.into(),
        span: "input".to_owned().into(),
        base_line: Unwritten,
        pattern: "z+".to_owned().into(),
        output: "whole".to_owned().into(),
        line_output: Unwritten,
        capture: Unwritten,
        capture_output: Unwritten,
        capture_text_output: Unwritten,
        capture_line_output: Unwritten,
        capture_texts: Vec::new(),
    };
    let pattern = Regex::new(args.pattern.as_ref()).unwrap();
    let mut observed = Vec::new();
    let mut fields = [73.into(), CellWord::default()];
    OccurrenceSinkService::from((
        &OccurrenceSinkService::default(),
        &pattern,
        &mut work.context,
        |row: &[CellWord]| {
            observed.push(row.iter().copied().map(u64::from).collect::<Vec<_>>());
            Ok(())
        },
    ))
    .occurrences(
        &args,
        SourceInterval {
            start: 5.into(),
            text: b"zz-z".as_slice().into(),
            following: FollowingByte::Other,
            line: 1.into(),
        },
        OccurrenceRow {
            fields: &mut fields,
            prefix: 1.into(),
        },
    )
    .unwrap();
    assert_eq!(
        observed,
        [[73, 0x0000_0005_0000_0007], [73, 0x0000_0008_0000_0009]]
    );
}
