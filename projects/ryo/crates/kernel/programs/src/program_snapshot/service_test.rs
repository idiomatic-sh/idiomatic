//! Round-trip parity, shared-plan reuse, and fail-closed restore tests for [`ProgramsSnapshot`].
use super::interface::ProgramSnapshotServicePort;
use super::types::OptionalSharedPlan;
use super::types::PlanLocationSnapshot;
use super::types::PlanPoolId;
use super::types::ProgramsRestoreFault;
use super::types::ProgramsSnapshotFault;
use crate::bind::interface::BindServicePort;
use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::bind::types::BoundPlanView;
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::composition::SnapshotParts;
use crate::load::interface::LoadServicePort;
use crate::load::types::ProgramAbsentWordView;
use crate::load::types::ProgramAdmissionView;
use crate::load::types::ProgramBasesView;
use crate::load::types::ProgramCoverageView;
use crate::load::types::ProgramCutView;
use crate::load::types::ProgramEmitView;
use crate::load::types::ProgramHostedView;
use crate::load::types::ProgramParts;
use crate::load::types::ProgramPlanView;
use crate::load::types::ProgramSymbolsView;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;

use crate::cases;
use crate::load::errors::RuleRefusal;
use crate::load::types::LinkedLanguage;
use crate::load::types::LoadEntry;
use crate::load::types::LoadRequest;
use crate::load::types::PackSource;
use crate::load::types::Programs;
use crate::load::types::RuleSource;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Instruments;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::WorkerRule;

use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;
use std::sync::Arc;

/// Construct a real [`LoadServicePort`] and `BindServicePort` backed by all kernel services.
fn real_services() -> (impl LoadServicePort, impl BindServicePort) {
    let syntax = crate::graph::reader(Off);
    let parse = ryo_ryoql::factory::new(syntax, Off);
    let lower_load = crate::lower_fixture::real_lower();
    let lower_bind = crate::lower_fixture::real_lower();
    let prepare_load = crate::prepare::preparation(crate::composition::symbols(Off), Off);
    let prepare_bind = crate::prepare::preparation(crate::composition::symbols(Off), Off);
    (
        crate::composition::load(LoadParts {
            parse,
            lower: lower_load,
            prepare: prepare_load,
            terms: crate::graph::terms(Off),
            catalog: crate::graph::relations(Off),
            dictionaries: crate::composition::symbols(Off),
            instruments: Off,
        })
        .loader(),
        crate::composition::bind(BindParts {
            lower: lower_bind,
            prepare: prepare_bind,
            catalog: crate::graph::relations(Off),
            dictionaries: crate::composition::symbols(Off),
            instruments: Off,
        })
        .binder(),
    )
}

/// Compiles two valid `syntax-tree` rules using `loader` and returns the loaded `Programs`.
fn load_two_sample_rules(loader: &impl LoadServicePort, language: &LinkedLanguage) -> Programs {
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let r0_id = cases::rule_id("rule_a");
    let r1_id = cases::rule_id("rule_b");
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
    let language = cases::sample_language();
    let original = load_two_sample_rules(&loader, &language);

    let kit = Recorder::default();
    let plan_kit = Recorder::default();
    let selected = crate::composition::snapshot(SnapshotParts {
        plan_codec: plan_snapshots(plan_kit.clone()),
        dictionaries: crate::composition::symbols(kit.clone()),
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
    assert!(!points.contains_key("ryo_operators::snapshot::service::snapshot_prepared"));
    assert_eq!(
        snap.plans.len(),
        1_usize,
        "shared plan deduplicated to a single PreparedSnapshot"
    );

    let restored = selected.restore_programs(snap).expect("restore succeeds");
    let plan_recording = plan_kit.snapshot().unwrap();
    let plan_points = &plan_recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        plan_points["ryo_operators::snapshot::service::snapshot_prepared"].calls,
        1
    );
    assert_eq!(
        plan_points["ryo_operators::snapshot::service::restore_prepared"].outcomes["Succeeded"],
        1
    );
    assert_eq!(
        ProgramAbsentWordView::from(&restored).0,
        ProgramAbsentWordView::from(&original).0
    );
    assert_eq!(
        ryo_symbols::lookup::types::TextCount::from(ProgramSymbolsView::from(&restored).0),
        ryo_symbols::lookup::types::TextCount::from(ProgramSymbolsView::from(&original).0)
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

    assert_metadata_preserved(&original, &restored);
    // Verify Bind::bind hits try_reuse_shared_plan on restored Programs and shares the exact PreparedProgram pointer.
    let mut words = crate::composition::symbols(Off).layer(ProgramSymbolsView::from(&restored).0);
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
    let bound_plan = BoundPlanView::from(&bound).0;
    assert!(
        std::ptr::eq(bound_plan, shared.plan.as_ref()),
        "Bind::bind must reuse the restored SharedLoadedPlan without re-preparing"
    );
}

#[test]
fn snapshot_rejects_refused_load_before_plan_encoding() {
    let (loader, _binder) = real_services();
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let bad_id = cases::rule_id("broken_rule");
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
    let languages = [cases::sample_language()];
    let refused_load = loader.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    });
    assert!(!refused_load.refused.is_empty());
    let kit = Recorder::default();
    let plan_kit = Recorder::default();
    assert_eq!(
        crate::composition::snapshot(SnapshotParts {
            plan_codec: plan_snapshots(plan_kit.clone()),
            dictionaries: crate::composition::symbols(kit.clone()),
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
    assert!(
        plan_recording.threads.is_empty(),
        "refused rules must never invoke the selected plan codec"
    );
}
#[test]
fn restore_rejects_corrupted_indices() {
    let (loader, _binder) = real_services();
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty catalog");
    let languages = [cases::sample_language()];
    // Valid baseline load to mutate into invalid snapshots.
    let ok_id = cases::rule_id("ok_rule");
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
    let codec = crate::composition::snapshot(SnapshotParts {
        plan_codec: plan_snapshots(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .snapshots();
    let valid = codec
        .snapshot_programs(&ok_load.programs)
        .expect("valid snapshot");

    let mut bad_absent = valid.clone();
    bad_absent.absent = TextId::from(u32::MAX);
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
fn plan_snapshots(kit: impl Instruments) -> impl SnapshotServicePort + Clone + Send + Sync {
    crate::composition::codec(kit)
}

#[test]
fn snapshot_rejects_refusals_and_validates_the_reserved_word() {
    check(&super::factory::new(
        plan_snapshots(Off),
        crate::composition::symbols(Off),
        Off,
    ));
}
fn check(service: &impl ProgramSnapshotServicePort) {
    let refused = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: 0_u32.into(),
        catalogs: Vec::new(),
        rules: vec![LoadEntry {
            rule: RuleOrdinal::from(73_u32),
            result: Err(RuleRefusal::NoEngineSchema),
        }],
    });
    let empty = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: 0_u32.into(),
        catalogs: Vec::new(),
        rules: Vec::new(),
    });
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

/// Compare each restored ordinal against its independently borrowed load metadata.
fn assert_metadata_preserved(original: &Programs, restored: &Programs) {
    // Verify per-rule metadata parity.
    for ordinal in [RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)] {
        assert_eq!(
            ProgramBasesView::from((restored, ordinal))
                .0
                .expect("recorded program metadata"),
            ProgramBasesView::from((original, ordinal))
                .0
                .expect("recorded program metadata")
        );
        assert_eq!(
            ProgramHostedView::from((restored, ordinal))
                .0
                .expect("recorded program metadata"),
            ProgramHostedView::from((original, ordinal))
                .0
                .expect("recorded program metadata")
        );
        assert_eq!(
            ProgramAdmissionView::from((restored, ordinal))
                .0
                .expect("recorded program metadata"),
            ProgramAdmissionView::from((original, ordinal))
                .0
                .expect("recorded program metadata")
        );
        assert_eq!(
            ProgramCoverageView::from((restored, ordinal, BindingSlice::Ordinary))
                .0
                .expect("recorded program metadata"),
            ProgramCoverageView::from((original, ordinal, BindingSlice::Ordinary))
                .0
                .expect("recorded program metadata")
        );
        assert_eq!(
            ProgramEmitView::from((restored, ordinal))
                .0
                .expect("recorded program metadata"),
            ProgramEmitView::from((original, ordinal))
                .0
                .expect("recorded program metadata")
        );
        assert_eq!(
            PreparedOverview::from(
                ProgramPlanView::from((restored, ordinal))
                    .0
                    .expect("recorded program metadata")
            )
            .node_count,
            PreparedOverview::from(
                ProgramPlanView::from((original, ordinal))
                    .0
                    .expect("recorded program metadata")
            )
            .node_count
        );
        let _cut = ProgramCutView::from((restored, ordinal))
            .0
            .expect("recorded program metadata");
    }
}

#[test]
fn an_independent_plan_of_the_same_size_stays_independent() {
    let (loader, _binder) = real_services();
    let original = load_two_sample_rules(&loader, &cases::sample_language());
    let codec = crate::composition::snapshot(SnapshotParts {
        plan_codec: plan_snapshots(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .snapshots();
    let mut snapshot = codec
        .snapshot_programs(&original)
        .expect("snapshot succeeds");
    assert_eq!(snapshot.plans.len(), 1);
    snapshot.plans.push(snapshot.plans[0].clone());
    snapshot.admitted[0].plan_id = PlanPoolId(1);
    let restored = codec.restore_programs(snapshot).expect("independent plan");
    let next = codec.snapshot_programs(&restored).expect("repeat snapshot");
    assert_eq!(next.plans.len(), 2);
    assert_eq!(next.admitted[0].plan_id, PlanPoolId(1));
    assert_eq!(next.admitted[1].plan_id, PlanPoolId(0));
}

#[test]
fn restored_plan_pool_retains_arbitrary_ids_and_aliases() {
    let (loader, _binder) = real_services();
    let original = load_two_sample_rules(&loader, &cases::sample_language());
    let codec = crate::composition::snapshot(SnapshotParts {
        plan_codec: plan_snapshots(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .snapshots();
    let mut snapshot = codec
        .snapshot_programs(&original)
        .expect("snapshot succeeds");
    snapshot.shared_build = OptionalSharedPlan::Absent;
    let restored = codec.restore_programs(snapshot).expect("no shared build");
    let next = codec.snapshot_programs(&restored).expect("recapture");
    assert_eq!(next.plans.len(), 1);
    assert_eq!(next.admitted.len(), 2);
    assert!(
        next.admitted
            .iter()
            .all(|record| record.plan_id == PlanPoolId(0))
    );
    assert!(matches!(next.shared_build, OptionalSharedPlan::Absent));
}

#[test]
fn restored_plan_pool_retains_nonzero_shared_id() {
    let (loader, _binder) = real_services();
    let original = load_two_sample_rules(&loader, &cases::sample_language());
    let codec = crate::composition::snapshot(SnapshotParts {
        plan_codec: plan_snapshots(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .snapshots();
    let mut snapshot = codec
        .snapshot_programs(&original)
        .expect("snapshot succeeds");
    snapshot.plans.push(snapshot.plans[0].clone());
    let OptionalSharedPlan::Shared(shared) = &mut snapshot.shared_build else {
        panic!("expected a shared build");
    };
    shared.shared_plan_id = PlanPoolId(1);
    snapshot.admitted[1].plan_id = PlanPoolId(1);
    let restored = codec
        .restore_programs(snapshot)
        .expect("nonzero shared plan");
    let next = codec.snapshot_programs(&restored).expect("recapture");
    assert_eq!(next.plans.len(), 2);
    assert_eq!(next.admitted[0].plan_id, PlanPoolId(0));
    assert_eq!(next.admitted[1].plan_id, PlanPoolId(1));
    let OptionalSharedPlan::Shared(recaptured) = next.shared_build else {
        panic!("expected restored shared build");
    };
    assert_eq!(recaptured.shared_plan_id, PlanPoolId(1));
}
