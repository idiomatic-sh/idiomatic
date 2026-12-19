//! Unit tests for `LowerService`: lowering, splitting, logical merging, judging, and observations.
use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, LogEvent, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::types::RuleRole;
use crate::lower::errors::PlanError;
use crate::lower::interface::LowerServicePort;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::ContextObservation;
use crate::lower::types::LowerRequest;
use crate::lower::types::ObservationProducer;
use crate::lower::types::PackPrograms;
use crate::lower::types::RuleContext;
use crate::lower::types::StepNodes;
use crate::partition::types::{RuleCut, RuleSlice};
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::description::types::HostColumnName;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedColumn;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::BoundObservationInput;
use ryo_ryoql::check::types::ObservationBindingName;
use ryo_ryoql::check::types::ObservationColumn;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

#[test]
fn lower_judge_and_merge_a_single_syntax_selection() {
    check(&super::factory::new(
        Off,
        setup::lower_parts(
            Off,
            setup::merge(
                setup::relations(Off),
                setup::operators(Off),
                Off,
                crate::lower::concepts::canonical::factory::new(Off),
            ),
            setup::passes(Off),
            setup::partition(Off),
        ),
        setup::stages(Off, crate::lower::concepts::canonical::factory::new(Off)),
    ));
}

fn check(service: &impl LowerServicePort) {
    let kinds = cases::sample_kinds();
    let packs = [lower_fixture::single_pack("selection", ALPHA_ROOT_QUERY)];
    let request = LowerRequest {
        packs: &packs,
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    };
    assert_eq!(
        service
            .lower(LowerRequest {
                packs: &[],
                hosted: &[],
                declared: &[],
                kinds: &kinds
            })
            .indices,
        std::collections::HashMap::new()
    );
    let plan = service.lower(request);
    assert_eq!(
        plan.indices,
        std::collections::HashMap::from([(RuleOrdinal::from(0_u32), Count::from(0_usize))])
    );
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(
        StepNodes::from(service.logical(&plan, &[]))
            .as_ref()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        Vec::<BindingNumber>::new()
    );
    let rules = [cases::worker_rule(0, 0, None, BindingSlice::Ordinary)];
    assert_eq!(
        StepNodes::from(service.logical(&plan, &rules))
            .as_ref()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![BindingNumber(Count::from(0_usize))]
    );
    let query = cases::check_query(ALPHA_ROOT_QUERY);
    assert_eq!(
        service.judge(&query, &kinds),
        Ok(crate::lower::types::JudgedQuery {
            // The runnable plan reads the syntax tree and then projects the selected fields.
            steps: ryo_operators::run::types::StepCount::from(2_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    let reversed = cases::check_query(
        r#"let a = select span, file from "syntax-tree" where kind = "alpha-root"; emit a subject file key(span);"#,
    );
    assert_eq!(
        service.judge(&reversed, &kinds),
        Ok(crate::lower::types::JudgedQuery {
            steps: ryo_operators::run::types::StepCount::from(2_u64),
            headings: ["span", "file"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    let unsupported = cases::check_query(
        r#"let a = select id, file, span from "syntax-tree" where kind = "gamma-root"; emit a subject file key(span);"#,
    );
    assert_eq!(
        service.judge(&unsupported, &kinds),
        Err(PlanError::UnknownKind(crate::lower::errors::UnknownKind {
            word: ryo_relations::description::types::KindWord::from("gamma-root".to_owned()),
            languages: ["alpha", "beta"]
                .map(|name| ryo_relations::description::types::LanguageName::from(name.to_owned()))
                .to_vec(),
        }))
    );
}

#[test]
fn judge_headings_and_step_counts() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let query = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select file, span, id as node_id from a;
emit b subject \"file\" key(\"span\");";
    let judged = service
        .judge(&cases::check_query(query), &kinds)
        .expect("valid query judges");
    assert!(u64::from(judged.steps) >= 2);
    let names: Vec<&str> = judged.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(names, vec!["file", "span", "node_id"]);
}

#[test]
fn given_bases_merge_by_alias_and_logical_merges_equal_steps() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let query = "\
let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
emit n subject \"file\" key(\"span\");";
    let pack = PackPrograms {
        rules: vec![
            lower_fixture::pack_rule(0, "r0", query),
            lower_fixture::pack_rule(1, "r1", query),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 2);

    let base_rel = plan.rules[0]
        .steps
        .iter()
        .find_map(|call| {
            if let OperatorCall::Base(rel) = call {
                Some(*rel)
            } else {
                None
            }
        })
        .expect("Base step");
    let b0 = BindingNumber(Count::from(0_usize));
    let b1 = BindingNumber(Count::from(1_usize));

    let same_alias = [
        cases::worker_rule(0, 0, Some((base_rel, 7)), BindingSlice::Ordinary),
        cases::worker_rule(1, 1, Some((base_rel, 7)), BindingSlice::Ordinary),
    ];
    let merged_same = StepNodes::from(service.logical(&plan, &same_alias));
    assert_eq!(
        merged_same[(b0, StepNumber::from(0_usize))],
        merged_same[(b1, StepNumber::from(0_usize))]
    );

    let diff_alias = [
        cases::worker_rule(0, 0, Some((base_rel, 1)), BindingSlice::Ordinary),
        cases::worker_rule(1, 1, Some((base_rel, 2)), BindingSlice::Ordinary),
    ];
    let merged_diff = StepNodes::from(service.logical(&plan, &diff_alias));
    assert_ne!(
        merged_diff[(b0, StepNumber::from(0_usize))],
        merged_diff[(b1, StepNumber::from(0_usize))]
    );

    // Construction and lookup refer to the same merged identifier.
    let custom_node = PlanNodeId::from(42_u32);
    let constructed = StepNodes::from(BTreeMap::from([(b0, vec![custom_node])]));
    assert_eq!(constructed[(b0, StepNumber::from(0_usize))], custom_node);
    assert_eq!(
        crate::lower::types::BindingNodes::from((&constructed, b0)),
        super::types::BindingNodes::Present([custom_node].as_slice())
    );
    assert_eq!(constructed.as_ref().get(&b0), Some(&vec![custom_node]));
}

#[test]
fn split_per_query_and_literal_interning_across_packs() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let q_a = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
emit a subject \"file\" key(\"span\");";
    let q_b = "\
let b = select id, file, span from \"syntax-tree\" where kind = \"beta-row\";
emit b subject \"file\" key(\"span\");";
    let pack = PackPrograms {
        rules: vec![
            lower_fixture::pack_rule(0, "rule-a", q_a),
            lower_fixture::pack_rule(1, "rule-b", q_b),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 2);
    // Each split rule retains only the steps reachable from its own emit.
    assert!(plan.rules[0].steps.len() <= 3);
    assert!(plan.rules[1].steps.len() <= 3);
    assert_eq!(usize::from(plan.indices[&RuleOrdinal::from(0_u32)]), 0);
    assert_eq!(usize::from(plan.indices[&RuleOrdinal::from(1_u32)]), 1);

    // Literal interning: equal literal rows across two separate packs share one Arc allocation.
    let rows_q = "\
let r = rows(from=[[\"same\", \"cell\"]], columns=[\"k\", \"v\"]);
emit r subject \"k\" key(\"v\");";
    let plan_rows = service.lower(LowerRequest {
        packs: &[
            lower_fixture::single_pack("p1", rows_q),
            lower_fixture::single_pack("p2", rows_q),
        ],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan_rows.unplanned.is_empty(), "{:?}", plan_rows.unplanned);
    let rows_0 = cases::find_rows(&plan_rows.rules[0].steps);
    let rows_1 = cases::find_rows(&plan_rows.rules[1].steps);
    assert!(
        std::ptr::eq(rows_0, rows_1),
        "equal literal rows across packs must share one Arc"
    );
}

#[test]
fn lower_enters_its_points_and_exposes_logical_columns() {
    let log = TestEventLog::default();
    let plan = lower_fixture::recording_lower_service(&log).lower(LowerRequest {
        packs: &[
            lower_fixture::single_pack("pack-1", ALPHA_ROOT_QUERY),
            lower_fixture::single_pack("pack-2", ALPHA_ROOT_QUERY),
        ],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 2);
    assert_ne!(plan.relations[0].shape.as_ref(), []);
    let events = log.events();
    let [first, .., last] = events.as_slice() else {
        panic!("expected an enclosing lower call");
    };
    cases::check_events(
        &[first.clone(), last.clone()],
        &[
            LogEvent::Enter("plan.lower".to_owned()),
            LogEvent::Leave {
                point: "plan.lower".to_owned(),
                counts: vec![("rows_in".to_owned(), 2), ("rows_out".to_owned(), 2)],
            },
        ],
    );
    assert_eq!(
        (
            count_enters(&events, "plan.lower"),
            count_leaves(&events, "plan.lower")
        ),
        (1, 1)
    );
    assert_eq!(
        (
            count_enters(&events, "plan.lower.pack"),
            count_leaves(&events, "plan.lower.pack")
        ),
        (2, 2)
    );
    assert_eq!(
        (
            count_enters(&events, "plan.partition"),
            count_enters(&events, "plan.kind_check")
        ),
        (2, 2)
    );
}

#[test]
fn observed_role_and_batch_producers_preserve_sparse_ordinals() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let producer_src = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
observe roots as \"seen-roots\";
emit roots subject \"file\" key(\"span\");";
    let consumer_src = "\
let items = select id, file, span from seen_roots;
emit items subject \"file\" key(\"span\");";

    let mut producer = lower_fixture::pack_rule(10, "prod", producer_src);
    producer.role = RuleRole::Observed;
    let mut consumer = lower_fixture::pack_rule(25, "cons", consumer_src);
    consumer.context = RuleContext {
        parameters: BTreeMap::new(),
        tables: Vec::new(),
        observations: vec![ContextObservation {
            name: ObservationName::from(String::from("seen_roots")),
            columns: vec![
                ColumnName::from(String::from("id")),
                ColumnName::from(String::from("file")),
                ColumnName::from(String::from("span")),
            ],
            producers: vec![ObservationProducer {
                rule: RuleOrdinal::from(10_u32),
                output: ObservationName::from(String::from("seen-roots")),
            }],
        }],
    };
    let pack = PackPrograms {
        rules: vec![producer, consumer],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 1);
    assert_eq!(plan.rules[0].rule, RuleOrdinal::from(25_u32));
    assert!(plan.indices.contains_key(&RuleOrdinal::from(25_u32)));
}

#[test]
fn judge_with_observations_and_lower_and_judge_refuse_alike() {
    let log = TestEventLog::default();
    let service = lower_fixture::recording_lower_service(&log);
    let kinds = cases::sample_kinds();
    let obs = vec![BoundObservationInput {
        name: ObservationBindingName::from(String::from("obs-in")),
        columns: vec![
            ObservationColumn {
                name: ColumnName::from(String::from("id")),
                kind: CellKind::Node,
            },
            ObservationColumn {
                name: ColumnName::from(String::from("file")),
                kind: CellKind::File,
            },
            ObservationColumn {
                name: ColumnName::from(String::from("span")),
                kind: CellKind::Span,
            },
        ],
        scope: StepScope::PerFile,
    }];
    let query = "\
let unused = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let used = select id, file, span from \"obs-in\";
emit used subject \"file\" key(\"span\");";
    let checked = cases::check_query_with(query, &[], Vec::new(), Vec::new(), obs);
    let judged = service
        .judge(&checked, &kinds)
        .expect("query with observations judges");
    assert_eq!(
        count_enters(
            &log.events(),
            "ryo_plan::lower::concepts::judge::service::build_judge_pack"
        ),
        0
    );
    assert_eq!(
        count_enters(
            &log.events(),
            "ryo_plan::lower::concepts::split::service::count_reachable_steps"
        ),
        0
    );
    assert!(u64::from(judged.steps) >= 2);

    let empty_vocab = KindVocabularies(Vec::new());
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("empty-kind", ALPHA_ROOT_QUERY)],
        hosted: &[],
        declared: &[],
        kinds: &empty_vocab,
    });
    assert_eq!(plan.unplanned.len(), 1);
    assert!(matches!(
        plan.unplanned[0].reason,
        PlanError::UnknownKind(_)
    ));
    drop(
        service
            .judge(&cases::check_query(ALPHA_ROOT_QUERY), &empty_vocab)
            .expect("empty vocab skips kind check"),
    );
}

#[test]
fn active_slice_and_frontier_subject() {
    let hosted = vec![HostedRelation {
        name: HostRelationName::from(String::from("project-tags")),
        columns: vec![
            HostedColumn {
                name: HostColumnName::from(String::from("tag")),
                kind: HostKind::Text,
            },
            HostedColumn {
                name: HostColumnName::from(String::from("group")),
                kind: HostKind::Text,
            },
        ],
    }];
    let split_q = "\
let n = select id, file, span, concat(kind, \"_tag\") as tag from \"syntax-tree\" where kind = \"alpha-root\";
let p = select tag, group from \"project-tags\";
let j = select l.file, l.span, r.group from n as l join p as r on l.tag = r.tag;
emit j subject \"file\" key(\"span\");";
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("frontier-sub", split_q)],
        hosted: &hosted,
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    if let RuleCut::Split(cut) = &plan.rules[0].cut {
        assert_ne!(cut.crossing.as_slice(), []);
        assert_ne!(cut.crossing[0].shape.as_ref(), []);
    }

    let slice_q = "\
let n = select id, file, span, text from \"syntax-tree\" where kind = \"alpha-root\";
let p = select tag, group from \"project-tags\";
let j = select l.file, l.span from n as l join p as r on l.text = r.tag;
emit j subject \"file\" key(\"span\");";
    let slice_plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("sliced", slice_q)],
        hosted: &hosted,
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(
        slice_plan.unplanned.is_empty(),
        "{:?}",
        slice_plan.unplanned
    );
    let chosen_slice = if matches!(slice_plan.rules[0].slice, RuleSlice::Sliced(_)) {
        BindingSlice::FileSlice
    } else {
        BindingSlice::Ordinary
    };
    let bindings = [
        cases::worker_rule(
            0,
            u32::from(slice_plan.rules[0].rule),
            None,
            BindingSlice::Ordinary,
        ),
        cases::worker_rule(1, u32::from(slice_plan.rules[0].rule), None, chosen_slice),
    ];
    let slots = StepNodes::from(lower_fixture::lower_service().logical(&slice_plan, &bindings));
    let base = StepNumber::from(0_usize);
    assert_eq!(
        slots[(BindingNumber(Count::from(1_usize)), base)],
        slots[(BindingNumber(Count::from(0_usize)), base)],
        "the file binding and whole rule share the syntax-tree base"
    );
}

#[test]
fn lowering_a_union_chain_keeps_only_distinct_reachable_inputs_and_one_emit() {
    let query = r#"
let a = select id, file, span from "syntax-tree" where kind = "alpha-root";
let b = select id, file, span from "syntax-tree" where kind = "alpha-item";
let c = select id, file, span from "syntax-tree" where kind = "alpha-call";
let pair = union(left=a, right=b);
let triple = union(left=pair, right=c);
let result = union(left=triple, right=a);
emit result subject "file" key("span");"#;
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("pack", query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let [rule] = plan.rules.as_slice() else {
        panic!("expected one emitting rule");
    };
    let [
        OperatorCall::Base(_),
        OperatorCall::Select(_),
        OperatorCall::Select(_),
        OperatorCall::Select(_),
        OperatorCall::Union(union),
    ] = rule.steps.as_slice()
    else {
        panic!("expected one base, three distinct selects and one reachable union");
    };
    assert_eq!(union.left, StepNumber::from(1_usize));
    assert_eq!(union.right, StepNumber::from(2_usize));
    assert_eq!(union.extra, [StepNumber::from(3_usize)]);
    assert!(
        matches!(&rule.emit, crate::expansion::types::RuleEmit::Written(emit) if usize::from(emit.step) == 4)
    );
    let verdict = service
        .judge(&cases::check_query(query), &kinds)
        .expect("valid union");
    assert_eq!(
        usize::try_from(u64::from(verdict.steps)),
        Ok(rule.steps.len())
    );
    let names: Vec<&str> = verdict.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(names, ["id", "file", "span"]);
}

#[test]
fn single_rule_validates_unused_kinds_before_pruning_disconnected_steps() {
    let query = r#"
let unused = select id, file, span from "syntax-tree" where kind = "absent-kind";
let kept = select id, file, span from "syntax-tree" where kind = "alpha-root";
emit kept subject "file" key("span");"#;
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("pack", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.rules.is_empty());
    assert_eq!(plan.unplanned.len(), 1);
    assert!(matches!(
        plan.unplanned[0].reason,
        PlanError::UnknownKind(_)
    ));
}
