//! Round-trip parity, shared-plan reuse, and fail-closed restore tests for [`ProgramsSnapshot`].

use super::types::{PlanLocationSnapshot, PlanPoolId, ProgramsRestoreFault, ProgramsSnapshotFault};
use crate::bind::interface::BindServicePort as _;
use crate::selection::interface::SelectionServicePort as _;

use super::interface::ProgramSnapshotServicePort;
use crate::bind::types::{BindLanguage, BindRequest};
use crate::cases::{TestEnv, rule_id, sample_language};
use crate::load::interface::LoadServicePort as _;
use crate::load::service::{
    absent_word, admission, bases, coverage, cut, emit, hosted, plan, symbols,
};
use crate::load::types::{LoadRequest, PackSource, RuleSource};
use instrumentation::Off;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};

use ryo_plan::lower::types::{BindingNumber, BindingSlice, RuleRole, WorkerRule};
use ryo_relations::{CatalogService, TermsService};
use ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new;
use ryo_ryoql::{QueryText, RuleText, RyoQlSyntaxService};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::types::Count;
use std::sync::Arc;

/// Construct a real [`LoadServicePort`] and `BindServicePort` backed by all kernel services.
fn real_services() -> (
    impl crate::load::interface::LoadServicePort,
    impl crate::bind::interface::BindServicePort,
) {
    let syntax = RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off);
    let parse = ryo_ryoql::factory::new(syntax, Off);
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let lower_load = crate::lower_fixture::real_lower();
    let lower_bind = crate::lower_fixture::real_lower();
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
        crate::factory::new(crate::selection::types::LoadParts {
            parse,
            lower: lower_load,
            prepare: prepare_load,
            terms: TermsService,
            catalog: CatalogService,
            dictionaries: ryo_symbols::factory::new(Off),
            instruments: Off,
        })
        .loader(),
        crate::factory::new(crate::selection::types::BindParts {
            lower: lower_bind,
            prepare: prepare_bind,
            catalog: CatalogService,
            dictionaries: ryo_symbols::factory::new(Off),
            instruments: Off,
        })
        .binder(),
    )
}

/// Compiles two valid `syntax-tree` rules using `loader` and returns the loaded `Programs`.
fn load_two_sample_rules(
    loader: &impl crate::load::interface::LoadServicePort,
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
    let selected = crate::factory::new(crate::selection::types::SnapshotParts {
        plan_codec: plan_snapshots(plan_kit.clone()),
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        instruments: kit.clone(),
    })
    .snapshots();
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
fn snapshot_rejects_refused_load_before_plan_encoding() {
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
    let plan_kit = instrumentation::recording::Recorder::default();
    assert_eq!(
        crate::factory::new(crate::selection::types::SnapshotParts {
            plan_codec: plan_snapshots(plan_kit.clone()),
            dictionaries: ryo_symbols::factory::new(kit.clone()),
            instruments: kit.clone(),
        })
        .snapshots()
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
    assert_eq!(
        points["ryo_programs::selection::service::snapshots"].calls,
        1
    );
    assert_eq!(points.len(), 2);
    // Refusal happens after construction but before the codec can process a plan.
    let plan_recording = plan_kit.snapshot().unwrap();
    let plan_points = &plan_recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        plan_points["ryo_operators::worker::service::snapshots"].calls,
        1
    );
    assert_eq!(plan_points.len(), 1);
}
#[test]
fn restore_rejects_corrupted_indices() {
    let (loader, _binder) = real_services();
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let languages = [sample_language()];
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
    let codec = crate::factory::new(crate::selection::types::SnapshotParts {
        plan_codec: plan_snapshots(Off),
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
    })
    .snapshots();
    let valid = codec
        .snapshot_programs(&ok_load.programs)
        .expect("valid snapshot");

    let mut bad_absent = valid.clone();
    bad_absent.absent = ryo_symbols::lookup::types::TextId::from(u32::MAX);
    assert_eq!(
        codec.restore_programs(bad_absent).unwrap_err(),
        ProgramsRestoreFault::InvalidAbsentWord
    );

    let mut bad_plan_idx = valid.clone();
    bad_plan_idx.admitted[0].plan_id = PlanPoolId(99_u32);
    assert_eq!(
        codec.restore_programs(bad_plan_idx).unwrap_err(),
        ProgramsRestoreFault::InvalidPlanIndex
    );

    let mut bad_loc = valid;
    bad_loc.plan_index = vec![PlanLocationSnapshot {
        rule_ordinal: RuleOrdinal::from(0_u32),
        catalog_index: Count::from(99_usize),
        planned_index: Count::from(0_usize),
    }];
    assert_eq!(
        codec.restore_programs(bad_loc).unwrap_err(),
        ProgramsRestoreFault::InvalidIndexTable
    );
}

/// Use the same worker configuration for the graph and both codec directions.
fn plan_snapshots(
    kit: impl instrumentation::Instruments,
) -> impl ryo_operators::SnapshotServicePort + Clone + Send + Sync {
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let tables = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}

#[test]
fn snapshot_rejects_refusals_and_validates_the_reserved_word() {
    check(&super::factory::new(
        plan_snapshots(Off),
        ryo_symbols::factory::new(Off),
        Off,
    ));
}
fn check(service: &impl ProgramSnapshotServicePort) {
    use crate::load::service::programs;
    use crate::load::types::{LoadEntry, RuleRefusal};
    use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
    let refused = programs(
        FrozenDictionary::default(),
        0_u32.into(),
        Vec::new(),
        vec![LoadEntry {
            rule: RuleOrdinal::from(73_u32),
            result: Err(RuleRefusal::NoEngineSchema),
        }],
    );
    let empty = programs(
        FrozenDictionary::default(),
        0_u32.into(),
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        service
            .snapshot_programs(&refused)
            .map(|snapshot| snapshot.absent),
        Err(ProgramsSnapshotFault::HasRefusals)
    );
    assert_eq!(
        service
            .snapshot_programs(&empty)
            .map(|snapshot| snapshot.absent),
        Ok(TextId::from(0_u32))
    );
    let mut invalid = service.snapshot_programs(&empty).unwrap();
    invalid.absent = TextId::from(1_u32);
    assert_eq!(
        service
            .restore_programs(invalid)
            .map(|programs| programs.as_ref().absent),
        Err(ProgramsRestoreFault::InvalidAbsentWord)
    );
    let absent = TextId::from(0_u32);
    let fresh = service.snapshot_programs(&empty).unwrap();
    assert_eq!(
        service
            .restore_programs(fresh)
            .map(|programs| programs.as_ref().absent),
        Ok(absent)
    );
}
