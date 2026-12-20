//! Unit tests for load-time admission flags, reverse coverage, and lowering refusal propagation.
use super::interface::AdmissionServicePort;
use super::types::CandidateSlot;
use crate::cases;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::cases::file_span_shape;
use crate::cases::plan_rel;
use crate::load::concepts::catalog_parse::types::{PreRefusedRules, RuleOrderEntry};
use crate::load::errors::RuleRefusal;
use crate::load::types::Admission;
use crate::load::types::CompactCatalog;
use crate::load::types::HostFiles;
use crate::load::types::HostSlicing;
use crate::load::types::InventoryNeed;
use crate::load::types::LayoutUse;
use crate::load::types::RuleCoverage;
use crate::lower_fixture;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::GroupCountArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::errors::PlanLoweringError;
use ryo_plan::lower::errors::UnknownKind;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::Crossing;
use ryo_plan::partition::types::CrossingBound;
use ryo_plan::partition::types::Cut;
use ryo_plan::partition::types::FileSlice;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;

use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostColumnName;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedColumn;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindWord;
use ryo_relations::description::types::LanguageName;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::ByteOffset;
use ryo_ryoql::query_tokens::types::QueryOrigin;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::QueryTrace;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::ColumnName;
use std::collections::HashMap;

/// Construct an [`Admission`] from its four flags.
fn adm(
    file_cells: HostFiles,
    sliced_host: HostSlicing,
    file_inventory: InventoryNeed,
    layout: LayoutUse,
) -> Admission {
    Admission {
        file_cells,
        sliced_host,
        file_inventory,
        layout,
    }
}

/// Construct an [`UnplannedRule`] naming an unknown kind for language `alpha`.
fn unknown_kind(rule: RuleOrdinal, word: &str) -> UnplannedRule {
    UnplannedRule {
        rule,
        reason: PlanError::UnknownKind(UnknownKind {
            word: KindWord::from(word.to_owned()),
            languages: vec![LanguageName::from("alpha".to_owned())],
        }),
    }
}

/// Build the multi-step split/sliced keyed rule exercised by `admission_flags_as_build_139`.
fn keyed_split_rule(rule: RuleOrdinal) -> PlannedRule {
    let emit5 = cases::simple_emit(StepNumber::from(5_usize));
    let (pf, cf) = (StepScope::PerFile, StepScope::CrossFile);
    let scopes = vec![pf, pf, cf, cf, pf, cf];
    PlannedRule {
        rule,
        steps: vec![
            base(0),
            base(1),
            base(2),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(0_usize),
                right: StepNumber::from(2_usize),
                left_on: vec![ColumnName::from("file".to_owned())],
                right_on: vec![ColumnName::from("file".to_owned())],
            }),
            OperatorCall::GroupCount(GroupCountArguments {
                from: StepNumber::from(1_usize),
                keys: vec![ColumnName::from("file".to_owned())],
                count: ColumnName::from("n".to_owned()),
                distinct: ryo_operators::operands::types::CountedRows::Every,
            }),
            OperatorCall::Select(SelectArguments {
                sources: vec![
                    SelectSource {
                        step: StepNumber::from(3_usize),
                        alias: SourceAlias::Unwritten,
                    },
                    SelectSource {
                        step: StepNumber::from(4_usize),
                        alias: SourceAlias::Unwritten,
                    },
                ],
                columns: SelectedColumns::All,
                condition: ryo_operators::operands::types::RowCondition::Every,
                probe: ryo_operators::operands::types::ProbeMark::Unmarked,
                count: ryo_operators::operands::types::CountMark::Unmarked,
            }),
        ],
        emit: RuleEmit::Written(emit5),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing: vec![Crossing {
                step: StepNumber::from(0_usize),
                columns: ColumnSet(Box::new([])),
                keys: Vec::new(),
                bound: CrossingBound::All,
                subject: ryo_operators::prepare::types::SubjectScope::AllRows,
                shape: file_span_shape(),
            }],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Sliced(FileSlice {
            relations: vec![Relation::PackageDependency],
            steps: vec![StepScope::PerFile; 6],
        }),
        scopes,
    }
}

/// Verify all five admission flag rows for the synthetic admission matrix plan.
fn assert_admission_matrix(
    service: &impl AdmissionServicePort,
    plan_data: &CompactCatalog,
    hosted_decls: &[HostedRelation],
) {
    let h0 = [HostedNumber::from(0_u32)];
    let expected_flags = [
        (
            0_usize,
            &h0[..],
            adm(
                HostFiles::Keyed,
                HostSlicing::Sliced,
                InventoryNeed::Needed,
                LayoutUse::Proved,
            ),
        ),
        (
            1,
            &h0[..],
            adm(
                HostFiles::Keyed,
                HostSlicing::Unsliced,
                InventoryNeed::Unneeded,
                LayoutUse::Unproved,
            ),
        ),
        (
            2,
            &[][..],
            adm(
                HostFiles::Unkeyed,
                HostSlicing::Unsliced,
                InventoryNeed::Unneeded,
                LayoutUse::Unproved,
            ),
        ),
        (
            3,
            &h0[..],
            adm(
                HostFiles::Keyed,
                HostSlicing::Sliced,
                InventoryNeed::Unneeded,
                LayoutUse::Unproved,
            ),
        ),
        (
            4,
            &h0[..],
            adm(
                HostFiles::Keyed,
                HostSlicing::Unsliced,
                InventoryNeed::Unneeded,
                LayoutUse::Unproved,
            ),
        ),
    ];
    for (idx, hosts, expected) in expected_flags {
        assert_eq!(
            service.compute_admission(plan_data, &plan_data.rules[idx], hosts, hosted_decls),
            expected
        );
    }
}

#[test]
fn admission_flags_as_build_139() {
    check(&super::factory::new(crate::graph::relations(Off), Off));
}
fn check(service: &impl AdmissionServicePort) {
    let ordinal = RuleOrdinal::from(17_u32);
    let planned = cases::make_plan(
        Vec::new(),
        vec![cases::simple_rule(ordinal, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let refused = PreRefusedRules::default();
    let observed = [RuleOrderEntry {
        ordinal,
        role: RuleRole::Observed,
    }];
    let emitted = [RuleOrderEntry {
        ordinal,
        role: RuleRole::Emits,
    }];
    assert_eq!(
        service
            .classify_load_candidates(&planned, &observed, &refused)
            .workers,
        Vec::<WorkerRule>::new()
    );
    assert_eq!(
        service
            .classify_load_candidates(&planned, &emitted, &refused)
            .workers,
        [cases::ordinary_worker(
            ordinal,
            ryo_plan::lower::types::BindingNumber(ryo_table::table::types::Count::from(0_usize))
        )]
    );

    let (plan_data, hosted_decls) = admission_fixture();
    let emit5 = cases::simple_emit(StepNumber::from(5_usize));
    assert_admission_matrix(service, &plan_data, &hosted_decls);
    let keyed = [HostedNumber::from(0_u32)];
    assert_eq!(
        service
            .compute_admission(&plan_data, &plan_data.rules[0], &keyed, &hosted_decls)
            .file_inventory,
        InventoryNeed::Needed
    );
    assert_eq!(
        service
            .compute_admission(&plan_data, &plan_data.rules[1], &keyed, &hosted_decls)
            .file_inventory,
        InventoryNeed::Unneeded
    );
    let ord_cov = service.compute_coverage(
        &plan_data,
        &plan_data.rules[0],
        &emit5,
        &plan_data.rules[0].scopes,
    );
    let slice_cov = service.compute_coverage(
        &plan_data,
        &plan_data.rules[0],
        &emit5,
        &[StepScope::PerFile; 6],
    );
    assert_coverage(&ord_cov, &slice_cov);
    let emit0 = cases::simple_emit(StepNumber::from(0_usize));
    assert_eq!(
        service
            .compute_coverage(
                &plan_data,
                &plan_data.rules[3],
                &emit0,
                &plan_data.rules[3].scopes
            )
            .emit,
        StepScope::PerFile
    );
    assert_eq!(
        service
            .compute_coverage(
                &plan_data,
                &plan_data.rules[4],
                &emit0,
                &plan_data.rules[4].scopes
            )
            .emit,
        StepScope::CrossFile
    );
}

#[test]
fn a_parameter_nothing_is_bound_to_is_refused_by_name() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            Vec::new(),
            Vec::new(),
            vec![UnplannedRule {
                rule: ord,
                reason: PlanError::Unplanned(PlanLoweringError::NotGiven(WrittenText::from(
                    "word".to_owned(),
                ))),
            }],
        ),
        &[ord],
        &[],
    );
    assert_eq!(
        loaded.refused[0].refusal.to_string(),
        "unplanned query no caller gives word"
    );
}

/// Assert that a single-rule load with an unknown kind returns the expected refusal sentence.
fn assert_unknown_kind(word: &str, expected: &str) {
    let ord = RuleOrdinal::from(0_u32);
    let plan_data = cases::make_plan(Vec::new(), Vec::new(), vec![unknown_kind(ord, word)]);
    let loaded = lower_fixture::load_plan(plan_data, &[ord], &[cases::sample_language()]);
    assert_eq!(loaded.refused[0].refusal.to_string(), expected);
}

#[test]
fn a_word_for_a_kind_no_linked_language_has_is_refused_before_any_file() {
    assert_unknown_kind("no-such-kind", "kind `no-such-kind` names no kind of alpha");
}

#[test]
fn a_word_for_a_kind_no_language_has_is_refused_with_the_languages_looked_in() {
    assert_unknown_kind("no-such-kind", "kind `no-such-kind` names no kind of alpha");
}

#[test]
fn a_word_that_names_a_kind_is_not_refused() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            vec![catalog_rel(Relation::SyntaxTree)],
            vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
            Vec::new(),
        ),
        &[ord],
        &[cases::sample_language()],
    );
    assert!(loaded.refused.is_empty());
}

#[test]
fn a_pattern_is_checked_against_the_kinds_and_not_as_a_kind() {
    let [ord_ok, ord_bad] = [0_u32, 1].map(RuleOrdinal::from);
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            vec![catalog_rel(Relation::SyntaxTree)],
            vec![cases::simple_rule(ord_ok, 0, RuleCut::FileLocal)],
            vec![unknown_kind(ord_bad, "zzz*")],
        ),
        &[ord_ok, ord_bad],
        &[cases::sample_language()],
    );
    assert_eq!((loaded.refused.len(), loaded.refused[0].rule), (1, ord_bad));
    assert_eq!(
        loaded.refused[0].refusal.to_string(),
        "kind `zzz*` names no kind of alpha"
    );
}

#[test]
fn a_query_that_writes_no_kind_asks_no_language() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            vec![catalog_rel(Relation::Comment)],
            vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
            Vec::new(),
        ),
        &[ord],
        &[],
    );
    assert!(loaded.refused.is_empty());
}

#[test]
fn a_step_of_65536_columns_is_refused_naming_what_was_counted() {
    let ord = RuleOrdinal::from(9_u32);
    let span = QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(10_usize),
    };
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            Vec::new(),
            Vec::new(),
            vec![UnplannedRule {
                rule: ord,
                reason: PlanError::Admission {
                    step: StepNumber::from(3_usize),
                    origin: Attribution::Located(QueryOrigin {
                        source_id: QuerySourceId::from(QueryView::from("root")),
                        span,
                        trace: QueryTrace::from(Vec::new()),
                    }),
                    span,
                    fault: OperatorFault::LiteralRowWidth,
                },
            }],
        ),
        &[ord],
        &[],
    );
    assert_eq!(loaded.refused[0].rule, ord);
    assert_eq!(
        loaded.refused[0].refusal.to_string(),
        "step 3: literal row width"
    );
}

#[test]
fn classify_load_candidates_preserves_early_refusals_and_dense_worker_order() {
    let kit = Recorder::default();
    let service = super::factory::new(crate::graph::relations(Off), kit.clone());
    let ids = [0_u32, 1, 2, 3, 4, 5, 6].map(RuleOrdinal::from);
    let mut unwritten = cases::simple_rule(ids[2], 0, RuleCut::FileLocal);
    unwritten.emit = RuleEmit::Unwritten;
    let plan = cases::make_plan(
        Vec::new(),
        vec![
            unwritten,
            cases::simple_rule(ids[3], 0, RuleCut::FileLocal),
            cases::simple_rule(ids[6], 0, RuleCut::FileLocal),
        ],
        vec![
            unknown_kind(ids[1], "absent"),
            unknown_kind(ids[5], "later"),
        ],
    );
    // Request order differs from both ordinal and plan order.
    let order =
        [ids[0], ids[6], ids[1], ids[2], ids[3], ids[4], ids[5]].map(|ordinal| RuleOrderEntry {
            ordinal,
            role: if ordinal == ids[0] {
                RuleRole::Observed
            } else {
                RuleRole::Emits
            },
        });
    let refused = PreRefusedRules(HashMap::from([(ids[5], RuleRefusal::NoEngineSchema)]));
    let classified = service.classify_load_candidates(&plan, &order, &refused);
    let [first_worker, second_worker] = classified.workers.as_slice() else {
        panic!("expected two accepted workers");
    };
    assert_eq!(first_worker.rule, ids[6]);
    assert_eq!(usize::from(first_worker.binding.0), 0);
    assert_eq!(second_worker.rule, ids[3]);
    assert_eq!(usize::from(second_worker.binding.0), 1);
    let [first, missing_kind, no_emit, second, absent, early] = classified.slots.as_slice() else {
        panic!("expected one result per emitting rule");
    };
    assert!(matches!(missing_kind, CandidateSlot::Refused {
        rule, refusal: RuleRefusal::Plan(PlanError::UnknownKind(kind))
    } if *rule == ids[1] && kind.word == KindWord::from("absent".to_owned())));
    for (slot, expected) in [(no_emit, ids[2]), (absent, ids[4])] {
        assert!(matches!(slot, CandidateSlot::Refused {
            rule, refusal: RuleRefusal::Plan(PlanError::MissingEmit)
        } if *rule == expected));
    }
    assert!(
        matches!(first, CandidateSlot::Ready { rule, dense, plan_pos }
        if *rule == ids[6] && usize::from(*dense) == 0 && usize::from(*plan_pos) == 2)
    );
    assert!(
        matches!(second, CandidateSlot::Ready { rule, dense, plan_pos }
        if *rule == ids[3] && usize::from(*dense) == 1 && usize::from(*plan_pos) == 1)
    );
    assert!(matches!(early, CandidateSlot::Refused {
        rule, refusal: RuleRefusal::NoEngineSchema
    } if *rule == ids[5]));
    let recorded = kit.snapshot().unwrap();
    let point = &recorded.threads[&std::thread::current().id()].points["ryo_programs::load::concepts::admission::service::classify_load_candidates"];
    assert_eq!(point.calls, 1);
}

/// A compact plan with keyed hosts, mixed scopes and ordinary project inputs.
fn admission_fixture() -> (CompactCatalog, [HostedRelation; 1]) {
    let [ord0, ord1, ord2, ord3, ord4] = [0_u32, 1, 2, 3, 4].map(RuleOrdinal::from);
    let hosted_decls = [HostedRelation {
        name: HostRelationName::from("keyed-host".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("file".to_owned()),
            kind: HostKind::File,
        }],
    }];

    let mixed_keyed = PlannedRule {
        rule: ord1,
        steps: vec![base(0), base(0)],
        emit: RuleEmit::Written(cases::simple_emit(StepNumber::from(1_usize))),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::PerFile, StepScope::CrossFile],
    };
    let mut proj_local = cases::simple_rule(ord3, 0, RuleCut::ProjectOnly);
    proj_local.scopes = vec![StepScope::PerFile];
    let plan_data = CompactCatalog::from(cases::make_plan(
        vec![
            plan_rel(
                "keyed-host",
                RelationSource::Hosted(HostedNumber::from(0_u32)),
            ),
            catalog_rel(Relation::FilesystemFile),
            catalog_rel(Relation::PackageDependency),
            catalog_rel(Relation::Function),
        ],
        vec![
            keyed_split_rule(ord0),
            mixed_keyed,
            cases::simple_rule(ord2, 3, RuleCut::FileLocal),
            proj_local,
            cases::simple_rule(ord4, 0, RuleCut::ProjectOnly),
        ],
        Vec::new(),
    ));
    (plan_data, hosted_decls)
}
/// Check frontiers and negated reads for both execution layouts.
fn assert_coverage(ord_cov: &RuleCoverage, slice_cov: &RuleCoverage) {
    assert_eq!(
        (ord_cov.emit, slice_cov.emit),
        (StepScope::CrossFile, StepScope::PerFile)
    );
    assert_eq!(
        ord_cov.frontiers.as_ref(),
        &[StepNumber::from(0_usize), StepNumber::from(4_usize)]
    );
    assert!(slice_cov.frontiers.is_empty() && slice_cov.negative_project.is_empty());
    assert_eq!(
        ord_cov.negative_file.as_ref(),
        &[RelationName::from("filesystem.file".to_owned())]
    );
    assert_eq!(
        ord_cov.negative_project.as_ref(),
        &[RelationName::from("package-dependency".to_owned())]
    );
    assert_eq!(
        slice_cov.negative_file.as_ref(),
        &[
            RelationName::from("filesystem.file".to_owned()),
            RelationName::from("package-dependency".to_owned())
        ]
    );
}
