//! Exercise every selected component through its production service contract.
use super::interface::SelectionServicePort;
use super::types::{BindParts, LoadParts, SnapshotParts};
use crate::bind::{
    interface::BindServicePort as _,
    types::{BindLanguage, BindRequest},
};
use crate::cases::{
    MissingBinding, MockLower, MockPrepare, TestEnv, base, catalog_rel, local_rule, make_plan,
    ordinary_worker,
};

use crate::program_snapshot::interface::ProgramSnapshotServicePort as _;
use instrumentation::Off;
use ryo_relations::{CatalogService, TermsService};
use ryo_symbols::intern::interface::InternServicePort as _;

#[test]
fn selected_components_handle_real_requests() {
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let dictionaries = ryo_symbols::factory::new(Off);
    let planned = local_rule(19_u32.into(), vec![base(0)], 0);
    let plan = make_plan(
        vec![catalog_rel(
            ryo_relations::catalog::types::Relation::Function,
        )],
        vec![planned],
        Vec::new(),
    );
    let loader = LoadParts {
        parse: ryo_ryoql::factory::new(
            ryo_ryoql::RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off),
            Off,
        ),
        lower: MockLower::with_plan(crate::lower_fixture::real_lower(), plan),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: dictionaries.clone(),
        instruments: Off,
    };
    let binder = BindParts {
        lower: MockLower::empty(crate::lower_fixture::real_lower()),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        catalog: CatalogService,
        dictionaries: dictionaries.clone(),
        instruments: Off,
    };
    let tables = ryo_table::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    let trees = ryo_tree::factory::new(Off, tables.row_lookup());
    let snapshots = SnapshotParts {
        plan_codec: ryo_operators::factory::new(Off, trees.lookup().clone()).snapshots(),
        dictionaries,
        instruments: Off,
    };
    check(
        super::factory::new(loader, Off),
        super::factory::new(binder, Off),
        super::factory::new(snapshots, Off),
    );
}
fn check<R, L, P, D, C>(
    load: impl SelectionServicePort<LoadParts<R, L, P, TermsService, CatalogService, D, Off>>,
    bind: impl SelectionServicePort<BindParts<L, P, CatalogService, D, Off>>,
    codec: impl SelectionServicePort<SnapshotParts<C, D, Off>>,
) where
    R: ryo_ryoql::parse::interface::ParseServicePort,
    L: ryo_plan::lower::interface::LowerServicePort,
    P: ryo_operators::Prepare + Send,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    C: ryo_operators::SnapshotServicePort + Clone + Send + Sync,
{
    let selected = load.loader();
    let ordinal = 19_u32.into();
    let loaded = crate::cases::load_pack(&selected, &["selected"], &[ordinal], &[]);
    assert_eq!(loaded.refused.len(), 0);
    assert_eq!(
        loaded.programs.as_ref().admitted_index.get(&ordinal),
        Some(&0_usize.into())
    );
    assert!(matches!(
        crate::program_cut(&loaded.programs, ordinal),
        ryo_plan::partition::types::RuleCut::FileLocal
    ));
    assert_eq!(
        u32::from(crate::program_emit(&loaded.programs, ordinal).subject_column),
        0
    );
    let empty = crate::programs(
        ryo_symbols::lookup::types::FrozenDictionary::default(),
        0_u32.into(),
        Vec::new(),
        Vec::new(),
    );
    let binding = ryo_plan::lower::types::BindingNumber(5.into());
    let workers = [ordinary_worker(73_u32.into(), binding)];
    let mut words = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let bind_request = BindRequest {
        language: BindLanguage::Unclaimed,
        bindings: &workers,
        kind_words: &[],
    };
    let expected = MissingBinding(binding);
    assert_eq!(
        bind.binder().bind(&empty, bind_request, &mut words),
        expected
    );
    assert_eq!(
        codec.snapshots().snapshot_programs(&empty).unwrap().absent,
        ryo_symbols::lookup::types::TextId::from(0_u32)
    );
}
