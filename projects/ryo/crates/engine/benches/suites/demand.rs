//! Demand resolution during a matched scan pass with full scan oracle checks.
use super::scan;
use super::scan::{ScanReplay, ScanSetup};
use crate::corpus;
use crate::corpus::Branch;
use crate::{graph, programs, screening, worker, workers};
use instrumentation::Off;
use ryo_engine::demand::interface::DemandServicePort;
use ryo_engine::demand::types::DemandRelation;
use ryo_engine::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as _;
use ryo_operators::prepare::types::{ColumnSet, Demand, RuleOrdinal};
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort as _;
use ryo_programs::bind::types::{BindLanguage, BindRequest};
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_tree::tree_read::types::Presence;

/// Verifies whole-relation column demand construction, widening, coverage, and group unioning.
fn verify_demand_contracts() -> Result<(), ReplayError> {
    let snapshot =
        ryo_engine::scan::concepts::catalog_snapshot::factory::new(graph::relations(Off), Off)
            .capture();
    let demand = ryo_engine::demand::factory::new(Off);
    let target = DemandRelation::from((&snapshot, Relation::Function));
    let full = DemandServicePort::full_columns(&demand, target);
    let keyed = Demand::Key {
        column: ColumnNumber::from(0_u32),
        key: CellWord::from(1_u64),
    };
    let safe = DemandServicePort::safe_whole_demand(&demand, target, &keyed);
    if !matches!(full, Demand::Columns(_))
        || DemandServicePort::demand_covers(&demand, safe.as_ref(), &full) != Presence::Present
        || DemandServicePort::demand_covers(&demand, &full, safe.as_ref()) != Presence::Present
        || DemandServicePort::demand_covers(&demand, &full, &Demand::Exists) != Presence::Present
        || DemandServicePort::demand_covers(&demand, &Demand::Exists, &full) != Presence::Absent
    {
        return Err(ReplayError::new(
            "demand full_columns, widening, or coverage diverged from contract",
        ));
    }
    let empty_target = DemandRelation {
        target: Relation::Function,
        width: Count::from(0_usize),
    };
    if !matches!(
        DemandServicePort::full_columns(&demand, empty_target),
        Demand::Exists
    ) {
        return Err(ReplayError::new(
            "zero-width DemandRelation must map to Demand::Exists",
        ));
    }
    let programs = programs::build_engine_programs("target");
    let dict_svc = worker::dictionaries(Off);
    let mut words = dict_svc.seeded(ProgramSymbolsView::from(&programs).0);
    let linked = screening::bench_linked_language();
    let rules = [WorkerRule {
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }];
    let bound = screening::build_binder(dict_svc.clone(), dict_svc).bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &rules,
            kind_words: &[],
        },
        &mut words,
    );
    let grouped = DemandServicePort::group_whole_demand(&demand, &bound, target);
    let single = Demand::Columns(ColumnSet(Box::from([ColumnNumber::from(0_u32)])));
    let merged = DemandServicePort::resolve_whole_demand(&demand, &bound, target, &single);
    if DemandServicePort::demand_covers(&demand, merged.as_ref(), grouped.as_ref())
        != Presence::Present
        || DemandServicePort::demand_covers(&demand, merged.as_ref(), &single) != Presence::Present
    {
        return Err(ReplayError::new(
            "group_whole_demand or resolve_whole_demand under-covered required columns",
        ));
    }
    Ok(())
}

/// Time per-file demand resolution while retaining the full scan oracle.
pub(crate) struct DemandReplay;

impl DemandReplay {
    /// Bind the scan worker to record the demand resolution point.
    pub(crate) fn bind(kit: &RecordingKit) -> impl ScanSetup<ComponentKit> + 'static + use<> {
        scan::bind_scan(workers::bind(kit.at_point("execute.scan.demand")))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for DemandReplay
where
    Setup: ScanSetup<ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.scan.demand");
    type Prepared = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Prepared;
    type Expected = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Expected;
    type Output<'a>
        = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: Setup,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, Setup>>::OPERATION,
            1,
        )?;
        verify_demand_contracts()?;
        scan::branch_case(capture, kit, Branch::Match)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::verify(expected, actual, checks);
    }
}
