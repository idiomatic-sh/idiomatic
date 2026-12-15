//! Exercise every selected component through its production service contract.
use super::interface::SelectionServicePort;
use super::types::{BindParts, LoadParts, SnapshotParts};
use crate::bind::{
    interface::BindServicePort as _,
    types::{BindLanguage, BindRequest},
};
use crate::cases::{
    ExpectedLoad, MissingBinding, MockLower, MockPrepare, TestEnv, base, catalog_rel, local_rule,
    make_plan, ordinary_worker,
};

use crate::load::{
    interface::LoadServicePort as _,
    types::{LoadRequest, PackSource, RuleSource},
};
use crate::program_snapshot::{
    interface::ProgramSnapshotServicePort as _, types::ProgramsSnapshotFault,
};
use instrumentation::Off;
use ryo_plan::lower::types::RuleRole;
use ryo_relations::{CatalogService, TermsService};
use ryo_ryoql::RuleText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::TextId;

#[test]
fn selected_components_handle_real_requests() {
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let dictionaries = ryo_symbols::factory::new(Off);
    let ordinal = 19_u32.into();
    let planned = local_rule(ordinal, vec![base(0)], 0);
    let plan = make_plan(
        vec![catalog_rel(
            ryo_relations::catalog::types::Relation::Function,
        )],
        vec![planned],
        Vec::new(),
    );
    let load_parts = |configured| LoadParts {
        parse: ryo_ryoql::factory::new(
            ryo_ryoql::RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off),
            Off,
        ),
        lower: MockLower::with_plan(crate::lower_fixture::real_lower(), configured),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: dictionaries.clone(),
        instruments: Off,
    };
    let selected = super::factory::new(load_parts(plan), Off).loader();
    let accepted = crate::cases::load_pack(&selected, &["selected"], &[ordinal], &[]);
    assert!(accepted.refused.is_empty(), "{:?}", accepted.refused);
    let index = &accepted.programs.as_ref().admitted_index;
    assert_eq!(index.len(), 1);
    assert_eq!(index.get(&ordinal), Some(&0_usize.into()));
    assert!(matches!(
        crate::program_cut(&accepted.programs, ordinal),
        ryo_plan::partition::types::RuleCut::FileLocal
    ));
    assert_eq!(
        u32::from(crate::program_emit(&accepted.programs, ordinal).subject_column),
        0
    );

    let loader = load_parts(make_plan(Vec::new(), Vec::new(), Vec::new()));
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
    // Both selectors use the same configuration. Each consumes its input once.
    let second = SnapshotParts {
        plan_codec: snapshots.plan_codec.clone(),
        dictionaries: snapshots.dictionaries.clone(),
        instruments: Off,
    };
    check(
        super::factory::new(loader, Off),
        super::factory::new(binder, Off),
        super::factory::new(snapshots, Off),
        super::factory::new(second, Off),
    );
}
fn check<R, L, P, D, C>(
    loading: impl SelectionServicePort<LoadParts<R, L, P, TermsService, CatalogService, D, Off>>,
    binding_owner: impl SelectionServicePort<BindParts<L, P, CatalogService, D, Off>>,
    codec: impl SelectionServicePort<SnapshotParts<C, D, Off>>,
    second: impl SelectionServicePort<SnapshotParts<C, D, Off>>,
) where
    R: ryo_ryoql::parse::interface::ParseServicePort,
    L: ryo_plan::lower::interface::LowerServicePort,
    P: ryo_operators::Prepare + Send,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    C: ryo_operators::SnapshotServicePort + Clone + Send + Sync,
{
    let ordinal = 19_u32.into();
    let modules = crate::cases::empty_catalog();
    let id = crate::cases::rule_id("selected");
    let text = RuleText::Written(crate::cases::SAMPLE_QUERY.to_owned().into());
    let rules = [RuleSource {
        rule: &id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal,
        tables: &[],
    }];
    let packs = [PackSource {
        modules: &modules,
        rules: &rules,
    }];
    let request = LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    };
    let missing = ExpectedLoad::MissingEmit(ordinal);
    assert_eq!(loading.loader().load(request), missing);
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
        binding_owner
            .binder()
            .bind(&empty, bind_request, &mut words),
        expected
    );
    let refused = crate::lower_fixture::load_plan(
        make_plan(Vec::new(), Vec::new(), Vec::new()),
        &[ordinal],
        &[],
    );
    assert_eq!(refused, missing);
    let absent = TextId::from(0_u32);
    assert_eq!(
        codec
            .snapshots()
            .snapshot_programs(&empty)
            .map(|snapshot| snapshot.absent),
        Ok(absent)
    );
    assert_eq!(
        second
            .snapshots()
            .snapshot_programs(&refused.programs)
            .map(|snapshot| snapshot.absent),
        Err(ProgramsSnapshotFault::HasRefusals)
    );
}
