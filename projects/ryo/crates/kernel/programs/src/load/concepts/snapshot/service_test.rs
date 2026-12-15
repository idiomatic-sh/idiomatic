//! Round-trip parity, shared-plan reuse, and fail-closed restore tests for [`ProgramsSnapshot`].

use super::types::{PlanLocationSnapshot, PlanPoolId, ProgramsRestoreFault, ProgramsSnapshotFault};
use crate::bind::interface::Bind as _;
use crate::bind::service::{BindEnv, BindService};
use crate::bind::types::{BindLanguage, BindRequest};
use crate::cases::{TestEnv, rule_id, sample_language};
use crate::load::interface::Load as _;
use crate::load::service::{
    LoadEnv, LoadService, absent_word, admission, bases, coverage, cut, emit, hosted, plan, symbols,
};
use crate::load::types::{LoadRequest, PackSource, RuleSource};
use crate::{ProgramSnapshotService, ProgramSnapshots as _};
use instrumentation::Off;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    KindCheckService, LowerParts, LowerService,
    lower::types::{BindingNumber, BindingSlice, RuleRole, WorkerRule},
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new;
use ryo_ryoql::{ParseService, QueryText, RuleText, RyoQlSyntaxService};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::types::Count;
use std::sync::Arc;

/// Concrete `LoadEnv` wired with real kernel services for snapshot round-trip tests.
struct RealLoadEnv<D>(std::marker::PhantomData<D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> LoadEnv
    for RealLoadEnv<D>
{
    type Dictionaries = D;
    type Parse = ParseService<RyoQlSyntaxService<TestEnv>, Off>;
    type Lower = LowerService<TestEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>;
    type Terms = TermsService;
    type Instruments = Off;
}

/// Concrete `BindEnv` wired with real kernel services for `try_reuse_shared_plan` verification.
struct RealBindEnv<D>(std::marker::PhantomData<D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> BindEnv
    for RealBindEnv<D>
{
    type Dictionaries = D;
    type Lower = LowerService<TestEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>;
    type Catalog = CatalogService;
    type Instruments = Off;
}

/// Construct a real [`LoadService`] and [`BindService`] backed by all kernel services.
fn real_services() -> (
    LoadService<
        RealLoadEnv<impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>,
    >,
    BindService<
        RealBindEnv<impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>,
    >,
) {
    let syntax = RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off);
    let parse = ParseService::new(syntax, Off);
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let lower_load = ryo_plan::factory::new(LowerParts {
        sessions: TestEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: Off,
        },
        expand: crate::cases::expansion(operators.clone(), Off),
        kind_check: KindCheckService::new(CatalogService, compare.clone(), Off),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower();
    let lower_bind = ryo_plan::factory::new(LowerParts {
        sessions: TestEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: Off,
        },
        expand: crate::cases::expansion(operators, Off),
        kind_check: KindCheckService::new(CatalogService, compare.clone(), Off),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower();
    let prepare_load = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            compare.clone(),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let prepare_bind = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            compare,
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    (
        LoadService::new(
            parse,
            lower_load,
            prepare_load,
            TermsService,
            ryo_symbols::factory::new(Off),
            Off,
        ),
        BindService::new(
            lower_bind,
            prepare_bind,
            CatalogService,
            ryo_symbols::factory::new(Off),
            Off,
        ),
    )
}

/// Compiles two valid `syntax-tree` rules using `loader` and returns the loaded `Programs`.
fn load_two_sample_rules(
    loader: &LoadService<
        RealLoadEnv<impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>,
    >,
    language: &crate::load::types::LinkedLanguage,
) -> crate::Programs {
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let r0_id = rule_id("rule_a");
    let r1_id = rule_id("rule_b");
    let r0_text = RuleText::Written(QueryText::from(
        r#"let items = select id, kind, text, file, span from "syntax-tree" where kind = "entry"; emit items subject "file" key("span");"#.to_owned(),
    ));
    let r1_text = RuleText::Written(QueryText::from(
        r#"let calls = select id, kind, text, file, span from "syntax-tree" where kind = "comment"; emit calls subject "file" key("span");"#.to_owned(),
    ));
    let rules = [
        RuleSource {
            rule: &r0_id,
            role: RuleRole::Emits,
            text: &r0_text,
            parameters: &[],
            observes: &[],
            ordinal: RuleOrdinal::from(0_u32),
            tables: &[],
        },
        RuleSource {
            rule: &r1_id,
            role: RuleRole::Emits,
            text: &r1_text,
            parameters: &[],
            observes: &[],
            ordinal: RuleOrdinal::from(1_u32),
            tables: &[],
        },
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [language.clone()];
    let compiled = loader.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    });
    assert!(compiled.refused.is_empty(), "all rules admitted");
    compiled.programs
}

#[test]
fn snapshot_and_restore_round_trips_shared_plan_and_hits_try_reuse_shared_plan() {
    let (loader, binder) = real_services();
    let language = sample_language();
    let original = load_two_sample_rules(&loader, &language);

    let kit = instrumentation::recording::Recorder::default();
    let plan_kit = instrumentation::recording::Recorder::default();
    let selected = ProgramSnapshotService::new(
        prepared_snapshots(plan_kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let snap = selected
        .snapshot_programs(&original)
        .expect("snapshot succeeds");
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_programs::load::concepts::snapshot::service::snapshot_programs"].outcomes["Succeeded"],
        1
    );
    assert!(
        !points
            .contains_key("ryo_operators::prepare::concepts::snapshot::service::snapshot_prepared")
    );
    assert_eq!(
        snap.plans.len(),
        1_usize,
        "shared plan deduplicated to a single PreparedSnapshot"
    );

    let restored = selected.restore_programs(snap).expect("restore succeeds");
    let plan_recording = plan_kit.snapshot().unwrap();
    let plan_points = &plan_recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        plan_points["ryo_operators::prepare::concepts::snapshot::service::snapshot_prepared"].calls,
        1
    );
    assert_eq!(
        plan_points["ryo_operators::prepare::concepts::snapshot::service::restore_prepared"]
            .outcomes["Succeeded"],
        1
    );
    assert_eq!(absent_word(&restored), absent_word(&original));
    assert_eq!(
        ryo_symbols::lookup::types::TextCount::from(symbols(&restored)),
        ryo_symbols::lookup::types::TextCount::from(symbols(&original))
    );

    // Verify Arc sharing between shared_build.plan and every admitted[i].plan.
    let state = restored.as_ref();
    let shared = state.shared_build.as_ref().expect("shared_build present");
    assert_eq!(state.admitted.len(), 2_usize);
    for record in &state.admitted {
        assert!(
            Arc::ptr_eq(&shared.plan, &record.plan),
            "restored admitted rule shares the single Arc<PreparedProgram>"
        );
    }

    // Verify per-rule metadata parity.
    for ordinal in [RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)] {
        assert_eq!(bases(&restored, ordinal), bases(&original, ordinal));
        assert_eq!(hosted(&restored, ordinal), hosted(&original, ordinal));
        assert_eq!(admission(&restored, ordinal), admission(&original, ordinal));
        assert_eq!(
            coverage(&restored, ordinal, BindingSlice::Ordinary),
            coverage(&original, ordinal, BindingSlice::Ordinary)
        );
        assert_eq!(emit(&restored, ordinal), emit(&original, ordinal));
        assert_eq!(
            ryo_operators::prepare::service::node_count(plan(&restored, ordinal)),
            ryo_operators::prepare::service::node_count(plan(&original, ordinal))
        );
        let _cut = cut(&restored, ordinal);
    }

    // Verify Bind::bind hits try_reuse_shared_plan on restored Programs and shares the exact PreparedProgram pointer.
    let mut words = ryo_symbols::factory::new(Off).layer(symbols(&restored));
    let merge_rules = vec![
        WorkerRule {
            rule: RuleOrdinal::from(0_u32),
            given: Vec::new(),
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
        },
        WorkerRule {
            rule: RuleOrdinal::from(1_u32),
            given: Vec::new(),
            binding: BindingNumber(Count::from(1_usize)),
            slice: BindingSlice::Ordinary,
        },
    ];
    let bound = binder.bind(
        &restored,
        BindRequest {
            language: BindLanguage::Claimed(&language),
            bindings: &merge_rules,
            kind_words: &[],
        },
        &mut words,
    );
    let bound_plan = crate::bind::service::plan(&bound);
    assert!(
        std::ptr::eq(bound_plan, shared.plan.as_ref()),
        "Bind::bind must reuse the restored SharedLoadedPlan without re-preparing"
    );
}

#[test]
fn snapshot_rejects_refused_load_and_restore_rejects_corrupted_indices() {
    let (loader, _binder) = real_services();
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let bad_id = rule_id("broken_rule");
    let bad_text = RuleText::Missing;
    let rules = [RuleSource {
        rule: &bad_id,
        role: RuleRole::Emits,
        text: &bad_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [sample_language()];
    let refused_load = loader.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    });
    assert!(!refused_load.refused.is_empty());
    let kit = instrumentation::recording::Recorder::default();
    assert_eq!(
        ProgramSnapshotService::new(
            prepared_snapshots(kit.clone()),
            ryo_symbols::factory::new(kit.clone()),
            kit.clone()
        )
        .snapshot_programs(&refused_load.programs)
        .unwrap_err(),
        ProgramsSnapshotFault::HasRefusals
    );

    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_programs::load::concepts::snapshot::service::snapshot_programs"].outcomes["Failed"],
        1
    );
    assert_eq!(points.len(), 1);

    // Valid baseline load to mutate into invalid snapshots.
    let ok_id = rule_id("ok_rule");
    let ok_text = RuleText::Written(QueryText::from(
        r#"let items = select id, file, span from "syntax-tree"; emit items subject "file" key("span");"#.to_owned(),
    ));
    let ok_rules = [RuleSource {
        rule: &ok_id,
        role: RuleRole::Emits,
        text: &ok_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let ok_packs = [PackSource {
        modules: &catalog,
        rules: &ok_rules,
    }];
    let ok_load = loader.load(LoadRequest {
        packs: &ok_packs,
        hosted: &[],
        languages: &languages,
    });
    let valid =
        ProgramSnapshotService::new(prepared_snapshots(Off), ryo_symbols::factory::new(Off), Off)
            .snapshot_programs(&ok_load.programs)
            .expect("valid snapshot");

    let mut bad_absent = valid.clone();
    bad_absent.absent = ryo_symbols::lookup::types::TextId::from(u32::MAX);
    assert_eq!(
        ProgramSnapshotService::new(prepared_snapshots(Off), ryo_symbols::factory::new(Off), Off)
            .restore_programs(bad_absent)
            .unwrap_err(),
        ProgramsRestoreFault::InvalidAbsentWord
    );

    let mut bad_plan_idx = valid.clone();
    bad_plan_idx.admitted[0].plan_id = PlanPoolId(99_u32);
    assert_eq!(
        ProgramSnapshotService::new(prepared_snapshots(Off), ryo_symbols::factory::new(Off), Off)
            .restore_programs(bad_plan_idx)
            .unwrap_err(),
        ProgramsRestoreFault::InvalidPlanIndex
    );

    let mut bad_loc = valid;
    bad_loc.plan_index = vec![PlanLocationSnapshot {
        rule_ordinal: RuleOrdinal::from(0_u32),
        catalog_index: Count::from(99_usize),
        planned_index: Count::from(0_usize),
    }];
    assert_eq!(
        ProgramSnapshotService::new(prepared_snapshots(Off), ryo_symbols::factory::new(Off), Off)
            .restore_programs(bad_loc)
            .unwrap_err(),
        ProgramsRestoreFault::InvalidIndexTable
    );
}

/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
fn prepared_snapshots<I>(kit: I) -> impl ryo_operators::PreparedSnapshots
where
    I: instrumentation::Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}
