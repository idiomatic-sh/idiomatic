//! Catalog identity is independent of a consumer's incomplete-input policy.
use super::interface::CompletenessServicePort;
use super::types::AbsenceSensitivity;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::interface::OperatorCatalogServicePort as _;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::steps::types::RelationInput;
use instrumentation::Off;
use ryo_table::table::types::Count;

struct BasePolicy(AbsenceSensitivity);

impl CompletenessServicePort for BasePolicy {
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity {
        if name == OperatorName::Base {
            self.0
        } else {
            AbsenceSensitivity::Monotonic
        }
    }
}

#[test]
fn policy_observes_the_same_catalog_identity_for_distinct_base_inputs() {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let left = OperatorCall::Base(RelationInput::from(2));
    let right = OperatorCall::Base(RelationInput::from(3));
    assert_ne!(left, right);
    let right_input = Count::from(1_usize);
    let filtered = BasePolicy(AbsenceSensitivity::OrderedRight(right_input));
    let withheld = BasePolicy(AbsenceSensitivity::WithholdInput(right_input));
    for call in [left, right] {
        let name = catalog.name(&call);
        assert_eq!(name, OperatorName::Base);
        assert_eq!(
            filtered.sensitivity_of(name),
            AbsenceSensitivity::OrderedRight(right_input)
        );
        assert_eq!(
            withheld.sensitivity_of(name),
            AbsenceSensitivity::WithholdInput(right_input)
        );
    }
}
