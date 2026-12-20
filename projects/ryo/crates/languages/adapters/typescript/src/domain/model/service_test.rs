//! Unit cases for `ModelService`.
use super::interface::ModelServicePort;
use super::types::LineStarts;
use super::types::{IndexState, ReadIndexes, ShapeTable};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::concepts::keys::interface::KeysServicePort as _;
use ryo_language::author::concepts::keys::types::InternedKey;
use ryo_language::author::concepts::keys::types::StructuralKeySlot;
use ryo_language::author::types::ByteSlice;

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

fn subject(service: &impl ModelServicePort, scenario: Scenario) -> bool {
    match scenario {
        Scenario::IndexLines => {
            let mut starts = LineStarts::from(vec![Offset::from(42_u32)]);
            service.line_starts(ByteSlice::from("é\r\na\rb\n".as_bytes()), &mut starts);
            let correct = starts.as_slice() == [0_u32, 4, 6, 8].map(Offset::from);
            service.line_starts(ByteSlice::from(&[][..]), &mut starts);
            correct && starts.as_slice() == [Offset::from(0_u32)]
        }
        Scenario::ClearRetainsCapacity => {
            let mut indexes = ReadIndexes::default();
            indexes.bindings.get_mut().state = IndexState::Indexed;
            indexes.lines.get_mut().push(Offset::from(42_u32));
            service.clear(&mut indexes);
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
                .0
                .resize(40_000_usize, StructuralKeySlot::Skipped);
            indexes
                .word_buf
                .get_mut()
                .0
                .push_str(&"x".repeat(32_768_usize));
            service.clear(&mut indexes);
            let shrunk = indexes.lines.get_mut().capacity() <= 4_096_usize
                && indexes.shapes.get_mut().classes.0.capacity() <= 16_384_usize
                && indexes.word_buf.get_mut().0.capacity() <= 4_096_usize;
            indexes.lines.get_mut().push(Offset::from(7_u32));
            shrunk && indexes.lines.get_mut().as_slice() == [Offset::from(7_u32)]
        }
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_language::author::concepts::keys::factory::new(QuietKit),
    ));
    let service = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::keys::factory::new(QuietKit),
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Observable postcondition of returning scratch storage to the pool.
#[derive(Debug)]
struct Empty;

impl PartialEq<Empty> for ShapeTable {
    fn eq(&self, _: &Empty) -> bool {
        self.classes.0.is_empty() && self.classes.0.capacity() <= 16_384
    }
}

impl PartialEq<Empty> for ReadIndexes {
    fn eq(&self, _: &Empty) -> bool {
        let bindings = self.bindings.borrow();
        let lines = self.lines.borrow();
        let word = self.word_buf.borrow();
        bindings.state == IndexState::Pending
            && bindings.names.is_empty()
            && *self.shapes.borrow() == Empty
            && lines.is_empty()
            && lines.capacity() <= 4096
            && word.0.is_empty()
            && word.0.capacity() <= 4096
    }
}

/// Check each mutation against independent values after first seeding old state.
fn check(service: &impl ModelServicePort) {
    let mut lines = LineStarts::from(vec![Offset::from(99_u32)]);
    let offsets = [0_u32, 3, 5].map(Offset::from);
    assert_ne!(lines.as_slice(), offsets);
    service.line_starts(ByteSlice::from("a\r\nb\n".as_bytes()), &mut lines);
    assert_eq!(lines.as_slice(), offsets);

    let empty = LineStarts::default();
    assert_ne!(lines, empty);
    service.release_lines(&mut lines);
    assert_eq!(lines, empty);

    let mut shapes = ShapeTable::default();
    shapes.classes.0.push(StructuralKeySlot::Skipped);
    // Intern the same empty key across two files. Each file must get
    // its own representative, even when its allocation is retained.
    let old = Position::from(11_u32);
    let current = Position::from(2_u32);
    assert_eq!(
        ryo_language::author::concepts::keys::factory::new(QuietKit)
            .intern_key(&mut shapes.index, old),
        InternedKey::Representative(old)
    );
    assert_eq!(
        ryo_language::author::concepts::keys::factory::new(QuietKit)
            .intern_key(&mut shapes.index, current),
        InternedKey::Representative(old)
    );
    assert_ne!(shapes, Empty);
    service.release_shapes(&mut shapes);
    assert_eq!(shapes, Empty);
    assert_eq!(
        ryo_language::author::concepts::keys::factory::new(QuietKit)
            .intern_key(&mut shapes.index, current),
        InternedKey::Representative(current)
    );

    let mut indexes = ReadIndexes::default();
    indexes.bindings.get_mut().state = IndexState::Indexed;
    indexes.lines.get_mut().push(Offset::from(5_u32));
    indexes.word_buf.get_mut().0.push('a');
    indexes
        .shapes
        .get_mut()
        .classes
        .0
        .push(StructuralKeySlot::Skipped);
    assert_ne!(indexes, Empty);
    service.clear(&mut indexes);
    assert_eq!(indexes, Empty);
}
