//! Unit tests for `plan_work_groups`.

use super::service::plan_work_groups;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::CrossFileRun;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::errors::FileRefusal;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::HostedNumber;
use ryo_relations::CatalogService;
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{Count, Shape, TableFill};

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;

impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }

    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

#[test]
fn plan_work_groups_empty_run_produces_zero_groups() {
    let joined: JoinedHandovers<TestStore> = JoinedHandovers {
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let run = CrossFileRun::<EmptyHost> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let plan = plan_work_groups(&CatalogService, &run, &[], &joined, &Off);
    assert_eq!(plan.tracker.scopes.len(), 0_usize);
    assert_eq!(plan.groups.len(), 0_usize);
}
