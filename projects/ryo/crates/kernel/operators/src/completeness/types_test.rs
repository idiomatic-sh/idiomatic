//! A consumer can select a scoped policy without changing the operator catalog.
use super::interface::CompletenessServicePort;
use super::types::AbsenceSensitivity;
use crate::operator_catalog::interface::OperatorCatalog;
use crate::operator_catalog::service::{OperatorCatalogService, OperatorItems};
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::steps::types::RelationInput;
use instrumentation::Off;
use ryo_table::table::types::Count;

struct ScopedPolicy<C> {
    catalog: C,
    scope: RelationInput,
    affected: AbsenceSensitivity,
}
impl<C> CompletenessServicePort for ScopedPolicy<C>
where
    C: OperatorCatalog,
{
    type Operators = C;

    fn operators(&self) -> &C {
        &self.catalog
    }

    fn sensitivity_of(&self, call: &OperatorCall) -> AbsenceSensitivity {
        if *call == OperatorCall::Base(self.scope) {
            self.affected
        } else {
            AbsenceSensitivity::Monotonic
        }
    }
}

#[test]
fn selection_distinguishes_filtering_from_withholding_for_the_same_input() {
    let catalog = OperatorCatalogService::new(OperatorItems::all(), Off);
    let scope = RelationInput::from(2);
    let call = OperatorCall::Base(scope);
    let other = OperatorCall::Base(RelationInput::from(3));
    let right = Count::from(1_usize);
    let filtered = ScopedPolicy {
        catalog: catalog.clone(),
        scope,
        affected: AbsenceSensitivity::OrderedRight(right),
    };
    let withheld = ScopedPolicy {
        catalog,
        scope,
        affected: AbsenceSensitivity::WithholdInput(right),
    };
    assert_eq!(filtered.operators().name(&call), OperatorName::Base);
    assert_eq!(withheld.operators().name(&call), OperatorName::Base);
    assert_eq!(
        filtered.sensitivity_of(&call),
        AbsenceSensitivity::OrderedRight(right)
    );
    assert_eq!(
        withheld.sensitivity_of(&call),
        AbsenceSensitivity::WithholdInput(right)
    );
    assert_eq!(
        withheld.sensitivity_of(&other),
        AbsenceSensitivity::Monotonic
    );
}
