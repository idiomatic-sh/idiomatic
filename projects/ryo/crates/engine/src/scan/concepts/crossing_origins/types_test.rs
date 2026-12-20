//! Unit tests for crossing origin and carried block types.

use super::types::CrossingOutput;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::types::CarriedBlock;
use crate::scan::types::CarriedInput;

#[test]
fn carried_block_and_crossing_output_round_trip() {
    let block = CarriedBlock::from(9_u32);
    assert_eq!(u32::from(block), 9_u32);
    assert_eq!(
        CarriedInput::Block(block),
        CarriedInput::Block(9_u32.into())
    );
    assert_ne!(CarriedInput::Empty, CarriedInput::Block(block));
    assert_eq!(CrossingOutput(3_usize).0, 3_usize);
    assert_ne!(WitnessAvailability::Known, WitnessAvailability::Unavailable);
}
