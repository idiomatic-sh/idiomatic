//! Unit tests for `ClosedPopulations` and `ProjectPopulation` reachability lookups.

use super::types::{
    ClosedPopulationKey, ClosedPopulations, CollectedPopulation, InventoryInputsDigest,
    OwnedAuthority, PopulationCatalog, ProjectPopulation,
};
use crate::cross_file::constants::CLOSED_POPULATION_LIMIT;
use crate::cross_file::types::{ProjectAuthority, ProjectReach, ProjectRoot};
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    FilePath, GivenProjectInventory, ProjectSearchScope, RootPath, SymbolTableService,
};
use ryo_operators::RuleOrdinal;
use ryo_relations::Relation;
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, PackTables};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

type StorePacked = <Store as PackTables>::Packed;

fn empty_collected() -> CollectedPopulation<StorePacked> {
    CollectedPopulation {
        tables: BTreeMap::new(),
        words: FrozenDictionary::default(),
        paths: Vec::new(),
        partials: Vec::new(),
        refused: Vec::new(),
        consulted: Vec::new(),
        observed: Vec::new(),
    }
}

#[test]
fn closed_populations_matches_full_key_and_evicts_beyond_limit() {
    let mut retained = ClosedPopulations::<StorePacked>::default();
    assert_eq!(retained.len(), Count::from(0_usize));
    let key_a = ClosedPopulationKey {
        root: RootPath::from("/repo".to_owned()),
        authority: OwnedAuthority::from(ProjectAuthority::Given),
        root_check: ProjectRoot::Usable,
        scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        inventory: vec![FilePath::from("a.txt".to_owned())],
        wanted: vec![Relation::PackageDependency],
        inputs_digest: InventoryInputsDigest([1_u64, 2_u64]),
    };
    let key_b = ClosedPopulationKey {
        authority: OwnedAuthority::from(ProjectAuthority::Disk(Path::new("/repo"))),
        ..key_a.clone()
    };
    retained.insert(key_a.clone(), empty_collected());
    assert!(retained.find(&key_a).is_some());
    assert!(retained.find(&key_b).is_none());
    assert_eq!(retained.len(), Count::from(1_usize));

    // Exceeding CLOSED_POPULATION_LIMIT evicts the oldest entries cleanly.
    for idx in 1_u64..=u64::try_from(CLOSED_POPULATION_LIMIT + 3_usize).unwrap_or(u64::MAX) {
        let key = ClosedPopulationKey {
            inputs_digest: InventoryInputsDigest([idx + 10_u64, idx]),
            ..key_a.clone()
        };
        retained.insert(key, empty_collected());
    }
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(retained.find(&key_a).is_none());
}

#[test]
fn project_population_defaults_unknown_rules_to_whole_project() {
    let mut reach = FxHashMap::default();
    let _prev = reach.insert(RuleOrdinal::from(1_u32), ProjectReach::PerFile);
    let pop = ProjectPopulation::<StorePacked, Off, SymbolTableService> {
        reach,
        parts: FxHashMap::default(),
        words: FrozenDictionary::default(),
        visit: None,
        catalog: PopulationCatalog::default(),
        symbols: Arc::new(SymbolTableService),
        instruments: Off,
    };
    assert_eq!(
        pop.per_file(RuleOrdinal::from(1_u32)),
        ProjectReach::PerFile
    );
    assert_eq!(
        pop.per_file(RuleOrdinal::from(9_u32)),
        ProjectReach::WholeProject
    );
}
