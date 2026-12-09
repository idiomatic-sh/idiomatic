//! Unit tests for `ClosedPopulations` and `ProjectPopulation` reachability lookups.

use super::types::{
    ClosedPopulationKey, ClosedPopulations, OwnedAuthority, PopulationState, ProjectPopulation,
};
use crate::cross_file::types::{ProjectAuthority, ProjectReach};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{FilePath, GivenProjectInventory, ProjectSearchScope, RootPath};
use ryo_operators::RuleOrdinal;
use ryo_relations::Relation;
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, PackTables};
use std::path::Path;

type StorePacked = <Store<ColumnPoolService<Off>, Off> as PackTables>::Packed;

#[test]
fn closed_populations_matches_full_key_including_scope_and_authority() {
    let mut retained = ClosedPopulations::<StorePacked>::default();
    assert_eq!(retained.len(), Count::from(0_usize));
    let key_a = ClosedPopulationKey {
        root: RootPath::from("/repo".to_owned()),
        authority: OwnedAuthority::from(ProjectAuthority::Given),
        scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        inventory: vec![FilePath::from("a.txt".to_owned())],
        wanted: vec![Relation::PackageDependency],
    };
    let key_b = ClosedPopulationKey {
        authority: OwnedAuthority::from(ProjectAuthority::Disk(Path::new("/repo"))),
        ..key_a.clone()
    };
    retained.insert(
        key_a.clone(),
        Err(crate::scan::errors::FileRefusal::OverBudget),
    );
    assert!(retained.find(&key_a).is_some());
    assert!(retained.find(&key_b).is_none());
    assert_eq!(retained.len(), Count::from(1_usize));
}

#[test]
fn project_population_defaults_unknown_rules_to_whole_project() {
    let mut reach = FxHashMap::default();
    let _prev = reach.insert(RuleOrdinal::from(1_u32), ProjectReach::PerFile);
    let pop = ProjectPopulation::<StorePacked, Off>::new(PopulationState {
        reach,
        parts: FxHashMap::default(),
        words: FrozenDictionary::default(),
        visit: None,
        instruments: Off,
    });
    assert_eq!(
        pop.per_file(RuleOrdinal::from(1_u32)),
        ProjectReach::PerFile
    );
    assert_eq!(
        pop.per_file(RuleOrdinal::from(9_u32)),
        ProjectReach::WholeProject
    );
}
