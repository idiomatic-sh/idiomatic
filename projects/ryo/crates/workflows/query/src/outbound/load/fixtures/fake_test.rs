//! Contract and scripted-response proofs for [`LoadFake`].
use super::super::super::interface::LoadOutboundPort as _;
use super::super::super::types::{LoadGroup, LoadGroups};
use super::{LoadFake, empty_loaded_rules};

#[test]
fn passes_contract_and_counts_loaded_groups() {
    let fake = LoadFake::new();
    crate::outbound::load::fixtures::contract::check(&fake);
    assert_eq!(fake.groups_loaded(), 2_usize);

    let scripted = LoadFake::scripted(vec![empty_loaded_rules()]);
    let group = [LoadGroup {
        packs: &[],
        hosted: &[],
        languages: &[],
    }];
    let results = scripted.load(LoadGroups { groups: &group });
    assert_eq!(results.0.len(), 1_usize);
    assert_eq!(scripted.groups_loaded(), 1_usize);
}
