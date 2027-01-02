//! External contract tests for `flat_tree_validator`.

use crate::composition;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_operators::flat_tree_validator;

#[test]
fn flat_tree_validator_service_enforces_structural_and_utf8_invariants() {
    let service = flat_tree_validator::factory::new(Off);
    let check = composition::prepare_flat_tree_validation(service);
    assert_eq!(check(), Flag::Raised);
}
