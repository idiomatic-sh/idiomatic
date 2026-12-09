//! Tests for witness compaction and invalid-pattern elimination.

use super::service::compact_and_optimize;
use crate::screen::concepts::compile::types::{
    NEED_ANY, NeedId, PatternSlot, ScreenNeed, WitnessProgram,
};
use crate::screen::concepts::patterns::types::{CompiledOutcome, CompiledPattern};

#[test]
fn refused_invalid_pattern_compacts_to_need_any() {
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
    state.patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    let invalid = NeedId(state.needs.len());
    state
        .needs
        .push(ScreenNeed::InvalidPattern(PatternSlot(0_usize)));
    state.roots.push(invalid);

    compact_and_optimize(state, &[]);
    assert_eq!(
        state.roots.first().copied(),
        Some(NEED_ANY),
        "refused pattern sentinel must compact to NEED_ANY so both polarities stay possible"
    );
}
