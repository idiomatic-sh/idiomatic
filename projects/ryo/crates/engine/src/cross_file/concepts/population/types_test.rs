//! Unit tests for `ClosedPopulations` and `ProjectPopulation` reachability lookups.

use super::service::ProjectPopulation;
use super::types::{
    ClosedPopulationKey, ClosedPopulations, CollectedPopulation, InventoryInputsDigest,
    OwnedAuthority, PopulationCatalog,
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
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::{pack_tables::interface::PackTablesServicePort as PackTables, table::types::Count};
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
    retained.insert(key_a.clone(), Arc::new(empty_collected()));
    assert!(retained.find(&key_a).is_some());
    assert!(retained.find(&key_b).is_none());
    assert_eq!(retained.len(), Count::from(1_usize));

    // Fill to capacity and promote key_a via find_and_promote so key_a stays hot while cold entries evict.
    let mut keys = Vec::new();
    for idx in 1_u64..u64::try_from(CLOSED_POPULATION_LIMIT).unwrap_or(u64::MAX) {
        let key = ClosedPopulationKey {
            inputs_digest: InventoryInputsDigest([idx + 10_u64, idx]),
            ..key_a.clone()
        };
        retained.insert(key.clone(), Arc::new(empty_collected()));
        keys.push(key);
    }
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(retained.find_and_promote(&key_a).is_some());

    // Inserting one more key must evict the oldest cold entry (keys[0]), NOT the promoted key_a.
    let overflow_key = ClosedPopulationKey {
        inputs_digest: InventoryInputsDigest([999_u64, 999_u64]),
        ..key_a.clone()
    };
    retained.insert(overflow_key.clone(), Arc::new(empty_collected()));
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(
        retained.find(&key_a).is_some(),
        "LRU-promoted hot entry must survive eviction"
    );
    assert!(
        retained.find(&keys[0]).is_none(),
        "least recently used cold entry must be evicted first"
    );
    assert!(retained.find(&overflow_key).is_some());

    // Exceeding CLOSED_POPULATION_LIMIT by a full window evicts key_a cleanly.
    for idx in
        1000_u64..1000_u64 + u64::try_from(CLOSED_POPULATION_LIMIT + 3_usize).unwrap_or(u64::MAX)
    {
        let key = ClosedPopulationKey {
            inputs_digest: InventoryInputsDigest([idx + 10_u64, idx]),
            ..key_a.clone()
        };
        retained.insert(key, Arc::new(empty_collected()));
    }
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(retained.find(&key_a).is_none());
}

#[test]
fn project_population_defaults_unknown_rules_to_whole_project() {
    let mut reach = FxHashMap::default();
    let _prev = reach.insert(RuleOrdinal::from(1_u32), ProjectReach::PerFile);
    let pop = ProjectPopulation::<
        Store,
        Off,
        SymbolTableService,
        ryo_relations::form::service::FormService<
            ryo_relations::cells::service::RowEncoder<Off>,
            ryo_relations::row_writer::service::RowWriterService<Off>,
            Off,
        >,
        _,
    > {
        stores: Arc::new(Store::default()),
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
        reach,
        parts: FxHashMap::default(),
        words: FrozenDictionary::default(),
        visit: None,
        catalog: PopulationCatalog::default(),
        interner: crate::cross_file::concepts::project_collect::service::SymbolInterner::new(
            Arc::new(SymbolTableService),
            ryo_symbols::factory::new(Off),
        ),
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
