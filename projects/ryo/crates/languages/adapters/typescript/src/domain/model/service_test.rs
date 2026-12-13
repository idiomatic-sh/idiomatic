//! Unit cases for `ModelService`.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::{IndexState, ReadIndexes};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Offset;

/// Scenarios for clearing per-file read indexes.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Mixed CRLF, LF and CR offsets are byte positions, including multibyte text.
    IndexLines,
    /// Clearing empties bindings and lines while preserving small capacity.
    ClearRetainsCapacity,
    /// Clearing shrinks oversized buffers from giant files back to soft caps and stays usable.
    ShrinkOversizedBuffers,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("line_index_replaces_old_offsets_and_folds_crlf"),
        word: Word::Succeeds,
        input: || Scenario::IndexLines,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("clearing_empties_indexes_and_resets_state"),
        word: Word::Succeeds,
        input: || Scenario::ClearRetainsCapacity,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("clearing_shrinks_oversized_buffers_to_soft_caps"),
        word: Word::Succeeds,
        input: || Scenario::ShrinkOversizedBuffers,
        expect: Expect::Value(true),
    },
];

fn subject(scenario: Scenario) -> bool {
    match scenario {
        Scenario::IndexLines => {
            use super::interface::IndexLines as _;
            let index = super::types::LineIndexer {
                instruments: crate::fixtures::contract::QuietKit,
            };
            let mut starts = vec![Offset::from(42_u32)];
            index.line_starts(
                ryo_language::ByteSlice::from("é\r\na\rb\n".as_bytes()),
                &mut starts,
            );
            let correct = starts == [0_u32, 4, 6, 8].map(Offset::from);
            index.line_starts(ryo_language::ByteSlice::from(&[][..]), &mut starts);
            correct && starts == [Offset::from(0_u32)]
        }
        Scenario::ClearRetainsCapacity => {
            let mut indexes = ReadIndexes::default();
            indexes.bindings.get_mut().state = IndexState::Indexed;
            indexes.lines.get_mut().push(Offset::from(42_u32));
            ModelService::new(
                crate::fixtures::contract::QuietKit,
                ryo_language::KeysService,
            )
            .clear(&mut indexes);
            indexes.bindings.get_mut().state == IndexState::Pending
                && indexes.lines.get_mut().is_empty()
                && indexes.lines.get_mut().capacity() >= 1
        }
        Scenario::ShrinkOversizedBuffers => {
            let mut indexes = ReadIndexes::default();
            indexes
                .lines
                .get_mut()
                .resize(32_768_usize, Offset::from(0_u32));
            indexes
                .shapes
                .get_mut()
                .classes
                .resize(40_000_usize, ryo_language::StructuralKeySlot::Skipped);
            indexes
                .word_buf
                .get_mut()
                .0
                .push_str(&"x".repeat(32_768_usize));
            ModelService::new(
                crate::fixtures::contract::QuietKit,
                ryo_language::KeysService,
            )
            .clear(&mut indexes);
            let shrunk = indexes.lines.get_mut().capacity() <= 4_096_usize
                && indexes.shapes.get_mut().classes.capacity() <= 16_384_usize
                && indexes.word_buf.get_mut().0.capacity() <= 4_096_usize;
            indexes.lines.get_mut().push(Offset::from(7_u32));
            shrunk && indexes.lines.get_mut().as_slice() == [Offset::from(7_u32)]
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
