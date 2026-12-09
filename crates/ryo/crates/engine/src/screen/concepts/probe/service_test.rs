//! Tests for bitset position iteration and direct byte pattern matching.

use super::service::{for_each_position, match_bytes_direct};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity, WitnessProgram};
use crate::screen::concepts::evaluate::types::{BitHit, WitnessBitMask};
use crate::screen::concepts::patterns::types::{CompiledOutcome, CompiledPattern};
use ryo_symbols::TextBytes;
use ryo_table::Position;

#[test]
fn for_each_position_visits_all_set_bits_in_order_and_refused_pattern_passes() {
    let mut mask = WitnessBitMask::default();
    mask.insert_position(Position::from(70_u32));
    mask.insert_position(Position::from(3_u32));
    let mut visited = Vec::new();
    for_each_position(&mask, |pos| visited.push(pos));
    assert_eq!(
        visited,
        vec![Position::from(3_u32), Position::from(70_u32)],
        "for_each_position must yield set positions in ascending order"
    );

    let mut program = WitnessProgram::empty();
    program.as_mut().patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    assert_eq!(
        match_bytes_direct(
            &program,
            PatternSlot(0_usize),
            TextBytes::from(b"demo".as_slice()),
            Polarity::Positive,
        ),
        BitHit::Present,
        "refused pattern must conservatively admit bytes"
    );
}
