//! Contract tests verifying every measuring point and outcome of `ryo_plan`.

use crate::fixtures;
use crate::recorder::Event;
use crate::recorder::EventLog;
use crate::recorder::IsolatedRecorder;
use instrumentation::Instruments as _;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::concepts::merge::interface::MergeServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::MergeKeys;
use ryo_plan::lower::types::PackPrograms;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::PreparedLogical;
use ryo_plan::lower::types::SharedPlanData;
use ryo_plan::lower::types::SplitRuleSteps;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::WorkerRule;
use std::collections::BTreeSet;

/// Expected nested point for merge.
const MERGE: &str = "ryo_plan::lower::concepts::merge::service::build_logical_plan";

/// Expected nested point for normalize.
const NORMALIZE: &str = "ryo_plan::lower::concepts::canonical::service::normalize_select";

#[test]
fn plan_enters_every_point() {
    let log = EventLog::default();
    let service = fixtures::plan_service(
        log.clone(),
        fixtures::standard_merge(log.clone(), log.clone()),
    );
    let kinds = fixtures::alpha_kinds();

    let valid_rule = "import keep from \"shared/filter\";\nlet data = rows(from=[[\"first\",\"second\"]], columns=[\"one\",\"two\"]);\nlet hits = keep(nodes=\"syntax-tree\", wanted=\"alpha_node\");\nlet bounds = span-bounds(from=hits, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet result = project(from=bounds, columns=[\"file\", \"span\"]);\nemit result subject \"file\" key(\"span\");";
    let bad_kind_rule = "let hits = select id, file, span from \"syntax-tree\" where kind = \"unknown_kind\";\nemit hits subject \"file\" key(\"span\");";
    let pack = fixtures::mixed_pack(valid_rule, bad_kind_rule);

    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(plan.rules.len(), 1, "unplanned: {:?}", plan.unplanned);
    assert_eq!(plan.unplanned.len(), 1);

    let worker_rules = fixtures::first_worker_rule();
    let (binding, step) = fixtures::first_binding_and_step();
    let first_node = StepNodes::from(service.logical(&plan, &worker_rules))[(binding, step)];
    assert_eq!(u32::from(first_node), 0_u32);

    let accepted_checked = fixtures::check_query(
        r#"let pair = join(left="syntax-tree", right="comment", left-on=["file"], right-on=["file"], output={id:["left", "id"], file:["left", "file"], span:["right", "span"]});
let tagged = extend(from=pair, values={"tag": "ok"});
let bounded = span-bounds(from=tagged, span="span", start-output="lo", end-output="hi");
let domain_nodes = select id from "syntax-tree";
let ancestors = axis(from=bounded, relation="syntax-child", direction=ancestor, domain=domain_nodes);
let replaced = replace(from=ancestors, text="tag", pattern="a+", replacement="b", output="out");
emit replaced subject file key(span);
"#,
    );
    let judged = service
        .judge(&accepted_checked, &kinds)
        .expect("valid query judges");
    assert!(u64::from(judged.steps) > 0);

    let refused_checked = fixtures::check_query(
        "let hits = select id, file, span from \"syntax-tree\" where kind = 1;\nemit hits subject \"file\" key(\"span\");",
    );
    drop(
        service
            .judge(&refused_checked, &kinds)
            .expect_err("type mismatch must be refused"),
    );

    assert_recorded_plan_events(&log.events());
}

fn assert_recorded_plan_events(events: &[Event]) {
    let entered: BTreeSet<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(point) => Some(point.as_str()),
            Event::Leave { .. } | Event::Outcome { .. } => None,
        })
        .collect();
    let expected_points: BTreeSet<&str> = [
        "plan.lower",
        "plan.lower.pack",
        "plan.expansion",
        "ryo_plan::expansion::concepts::statements::service::build_fragment_scope",
        "ryo_plan::expansion::concepts::parsers::service::take_constant_rows",
        "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call",
        "ryo_plan::expansion::concepts::join::service::lower_join_select",
        "ryo_plan::expansion::concepts::filters::service::lower_select_condition",
        "ryo_plan::expansion::concepts::relations::service::resolve_relation",
        "ryo_plan::expansion::concepts::arguments::service::deduplicate_args",
        "ryo_plan::expansion::concepts::operators::service::build_operator_call",
        "ryo_plan::expansion::concepts::state::service::prepare_rule_scope",
        "ryo_plan::expansion::concepts::pack::service::finish_written_program",
        "plan.typing",
        "operators.catalog.shape",
        "relations.catalog.resolve",
        "relations.description.columns",
        "ryo_plan::typing_sessions::service::session",
        "ryo_plan::typing::concepts::statement_typing::service::run_typing",
        "ryo_plan::typing::concepts::patterns::service::type_replace",
        "ryo_plan::typing::concepts::graph::service::type_axis",
        "ryo_plan::typing::concepts::grouping::service::type_span_bounds",
        "ryo_plan::typing::concepts::reshape::service::type_reshape",
        "ryo_plan::typing::concepts::checks::service::output_headings",
        "ryo_plan::typing::concepts::resolve::service::resolve_source",
        "ryo_plan::typing::concepts::conditions::service::check_conditions",
        "ryo_plan::typing::concepts::calls::service::type_call",
        "ryo_plan::typing::concepts::select::service::type_select",
        "plan.passes.uses",
        "plan.passes.semijoins",
        "plan.passes.counts",
        "plan.passes.axes",
        "ryo_plan::partition::concepts::pushdown::service::pushdown_cut_filters",
        "ryo_plan::partition::concepts::anchors::service::project_catalog_relations",
        "ryo_plan::partition::concepts::classify::service::classify",
        "ryo_plan::lower::concepts::unfold::service::unfold_base_projections",
        "ryo_plan::lower::concepts::step_intern::service::intern_steps",
        "ryo_plan::lower::concepts::projection_bases::service::collect_unique_keys",
        MERGE,
        NORMALIZE,
        "ryo_plan::passes::concepts::reachability::service::find_probes",
        "ryo_plan::passes::concepts::axis_marks::service::mark_axes",
        "ryo_plan::passes::concepts::expressions::service::mark_pushdowns",
        "plan.partition",
        "ryo_plan::partition::concepts::crossings::service::compute_rule_cut",
        "ryo_plan::partition::concepts::locality::service::classify_scopes",
        "plan.kind_check",
        "plan.logical",
        "plan.judge",
        "ryo_plan::lower::concepts::judge::service::build_judge_pack",
        "ryo_plan::lower::concepts::split::service::count_reachable_steps",
    ]
    .into_iter()
    .collect();
    assert_eq!(entered, expected_points, "every PlanPoint must be entered");

    let enter_count = events
        .iter()
        .filter(|event| matches!(event, Event::Enter(_)))
        .count();
    let leave_count = events
        .iter()
        .filter(|event| matches!(event, Event::Leave { .. }))
        .count();
    assert_eq!(enter_count, leave_count);

    let lower_outcomes: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Outcome { point, outcome } if point == "plan.lower" => Some(outcome.as_str()),
            Event::Enter(_) | Event::Leave { .. } | Event::Outcome { .. } => None,
        })
        .collect();
    assert_eq!(lower_outcomes, vec!["accepted", "refused"]);

    let judge_outcomes: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Outcome { point, outcome } if point == "plan.judge" => Some(outcome.as_str()),
            Event::Enter(_) | Event::Leave { .. } | Event::Outcome { .. } => None,
        })
        .collect();
    assert_eq!(judge_outcomes, vec!["accepted", "refused"]);
}

#[test]
fn caller_selects_merge_implementation_and_normalization_recorder() {
    let outer = EventLog::default();
    let merge = EventLog::default();
    let normalization = EventLog::default();
    let standard = fixtures::plan_service(
        outer.clone(),
        fixtures::standard_merge(outer.clone(), outer.clone()),
    );
    let audit = EventLog::default();
    let alternate = fixtures::plan_service(
        outer.clone(),
        Audited {
            inner: fixtures::standard_merge(
                IsolatedRecorder(merge.clone()),
                IsolatedRecorder(normalization.clone()),
            ),
            audit: audit.clone(),
        },
    );
    let pack = fixtures::mixed_pack(
        "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha_node\";\nemit n subject file key(span);",
        "let n = select id, file, span from \"syntax-tree\" where kind = \"unknown_kind\";\nemit n subject file key(span);",
    );
    let entered = |log: &EventLog, name: &str| {
        log.events()
            .iter()
            .filter(|event| matches!(event,Event::Enter(point) if point==name))
            .count()
    };
    check_merge(&standard, &pack);
    let outer_merge = entered(&outer, MERGE);
    let outer_normalize = entered(&outer, NORMALIZE);
    assert_eq!(outer_merge, 1);
    assert!(outer_normalize > 0);
    assert_eq!(merge.events(), []);
    assert_eq!(normalization.events(), []);
    assert_eq!(audit.events(), []);
    check_merge(&alternate, &pack);
    assert_eq!(entered(&audit, AUDIT_PACK), 1);
    assert_eq!(entered(&audit, AUDIT_GRAPH), 1);
    assert_eq!(entered(&outer, MERGE), outer_merge);
    assert_eq!(entered(&outer, NORMALIZE), outer_normalize);
    assert_eq!(entered(&merge, MERGE), 1);
    assert_eq!(entered(&normalization, NORMALIZE), outer_normalize);
    assert_eq!(entered(&merge, NORMALIZE), 0);
    assert_eq!(entered(&normalization, MERGE), 0);
}

fn check_merge(service: &impl LowerServicePort, pack: &PackPrograms) {
    let plan = service.lower(LowerRequest {
        packs: std::slice::from_ref(pack),
        hosted: &[],
        declared: &[],
        kinds: &fixtures::alpha_kinds(),
    });
    assert_eq!(plan.rules.len(), 1);
    assert_eq!(plan.unplanned.len(), 1);
    {
        let nodes = StepNodes::from(service.logical(&plan, &fixtures::first_worker_rule()));
        let (binding, step) = fixtures::first_binding_and_step();
        assert_eq!(u32::from(nodes[(binding, step)]), 0_u32);
    };
}

const AUDIT_PACK: &str = "test.audit.pack";
const AUDIT_GRAPH: &str = "test.audit.graph";

/// Observe actual calls at the selected merge boundary.
struct Audited<S> {
    inner: S,
    audit: EventLog,
}

impl<S: MergeServicePort> MergeServicePort for Audited<S> {
    fn normalize_pack(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        shared: &mut SharedPlanData,
    ) -> MergeKeys {
        self.audit.measure(AUDIT_PACK.into(), || {
            self.inner.normalize_pack(steps, plan, shared)
        })
    }

    fn normalize_rewritten_rule(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &MergeKeys,
        shared: &mut SharedPlanData,
        ordinal: RuleOrdinal,
        emit: &RuleEmit,
    ) -> SplitRuleSteps {
        self.inner
            .normalize_rewritten_rule(steps, plan, keys, shared, ordinal, emit)
    }

    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        self.audit.measure(AUDIT_GRAPH.into(), || {
            self.inner.build_logical_plan(plan, rules)
        })
    }
}
