//! Contract tests verifying every measuring point and outcome of `ryo_plan`.

use crate::fixtures::{
    MergeSessions, alpha_kinds, check_query, first_binding_and_step, first_worker_rule, mixed_pack,
    plan_service, standard_merge,
};
use crate::recorder::{Event, EventLog, IsolatedRecorder};
use ryo_plan::{lower::interface::LowerServicePort as _, lower::types::LowerRequest};
use std::collections::BTreeSet;

/// Expected nested point for merge.
const MERGE: &str = "ryo_plan::lower::concepts::merge::service::build_logical_plan";

/// Expected nested point for normalize.
const NORMALIZE: &str = "ryo_plan::lower::concepts::canonical::service::normalize_select";

#[test]
fn plan_enters_every_point() {
    let log = EventLog::default();
    let service = plan_service(log.clone(), standard_merge(log.clone(), log.clone()));
    let kinds = alpha_kinds();

    let valid_rule = "import keep from \"shared/filter\";\nlet data = rows(from=[[\"first\",\"second\"]], columns=[\"one\",\"two\"]);\nlet hits = keep(nodes=\"syntax-tree\", wanted=\"alpha_node\");\nlet bounds = span-bounds(from=hits, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet result = project(from=bounds, columns=[\"file\", \"span\"]);\nemit result subject \"file\" key(\"span\");";
    let bad_kind_rule = "let hits = select id, file, span from \"syntax-tree\" where kind = \"unknown_kind\";\nemit hits subject \"file\" key(\"span\");";
    let pack = mixed_pack(valid_rule, bad_kind_rule);

    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(plan.rules.len(), 1, "unplanned: {:?}", plan.unplanned);
    assert_eq!(plan.unplanned.len(), 1);

    let worker_rules = first_worker_rule();
    let (binding, step) = first_binding_and_step();
    let node_count = service.logical(&plan, &worker_rules, |_program, nodes| {
        let _mapped = ryo_plan::lower::service::node(&nodes, binding, step);
        1_usize
    });
    assert_eq!(node_count, 1);

    let accepted_checked = check_query(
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

    let refused_checked = check_query(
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
        "ryo_plan::lower::concepts::intern::service::intern_steps",
        "ryo_plan::lower::concepts::bases::service::collect_unique_keys",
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

use ryo_plan::factory::new;
use ryo_plan::typing::types::{PreparedTyping, TypingRefusal};
use ryo_plan::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use ryo_plan::{
    typing::errors::TypingError,
    typing::interface::TypingServicePort as _,
    typing::types::{LocatedFault, TypedQuery},
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::Attribution;

/// Decorate the real session with a refusal after output checking.
struct RefuseOutput<S>(S);

/// Select the decorator while keeping the recorder owned by the standard session.
struct RefusingSessions<S>(S);

impl<S: TypingSessionsServicePort<Instruments = IsolatedRecorder>> TypingSessionsServicePort
    for RefusingSessions<S>
{
    type Instruments = IsolatedRecorder;

    fn instruments(&self) -> &Self::Instruments {
        self.0.instruments()
    }

    fn session(&self) -> impl StatementTypingServicePort {
        RefuseOutput(self.0.session())
    }
}

impl<S: StatementTypingServicePort> StatementTypingServicePort for RefuseOutput<S> {
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal> {
        let span = prepared.as_ref().linked.emit.span;
        let typed = self.0.run_typing(prepared)?;
        Err(TypingRefusal {
            steps: typed.steps,
            fault: Box::new(LocatedFault {
                origin: Attribution::Unlocated,
                error: TypingError::KindMismatch { span },
            }),
        })
    }
}

#[test]
fn caller_selects_the_statement_session_and_its_recorder() {
    let query = check_query(
        "let n = select id, file, span from \"syntax-tree\";\nemit n subject file key(span);",
    );
    let standard_log = EventLog::default();
    let alternate_log = EventLog::default();
    let standard = new((
        CatalogService,
        DescriptionService,
        TermsService,
        new(IsolatedRecorder(standard_log.clone())).sessions(),
    ))
    .typing();
    let alternate = new((
        CatalogService,
        DescriptionService,
        TermsService,
        RefusingSessions(new(IsolatedRecorder(alternate_log.clone())).sessions()),
    ))
    .typing();
    let typed = standard.check(&query).expect("standard statement checker");
    let headings: Vec<&str> = typed.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(headings, ["id", "file", "span"]);
    assert_eq!(u64::from(typed.steps), 1);
    let events = standard_log.events();
    assert_eq!(alternate_log.events(), Vec::<Event>::new());
    assert_eq!(
        events.first(),
        Some(&Event::Enter(String::from("plan.typing")))
    );
    assert!(events.contains(&Event::Enter(String::from(
        "ryo_plan::typing::concepts::checks::service::output_headings"
    ))));
    assert_eq!(
        events.last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 1)],
        })
    );
    let fault = alternate
        .check(&query)
        .expect_err("replacement checker rejects the same query");
    assert_eq!(
        fault.error,
        TypingError::KindMismatch {
            span: query.linked.emit.span
        }
    );
    assert_eq!(standard_log.events(), events);
    assert_eq!(alternate_log.events(), events);

    // A refusal in the alternate session cannot affect a later standard query.
    let repeated = standard
        .check(&query)
        .expect("the original session still accepts");
    assert_eq!(repeated, typed);
    assert_eq!(
        standard_log.events(),
        [events.as_slice(), events.as_slice()].concat()
    );
    assert_eq!(alternate_log.events(), events);
}

#[test]
fn typing_counts_only_steps_completed_before_a_refusal() {
    use ryo_relations::description::types::{
        HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation,
    };

    let mut query = check_query(
        "let n = select id, file, span, kind from \"syntax-tree\";\n\
         let bad = select file, span from n where kind = 1;\n\
         emit bad subject file key(span);",
    );
    let log = EventLog::default();
    let standard = new((
        CatalogService,
        DescriptionService,
        TermsService,
        new(log.clone()).sessions(),
    ))
    .typing();
    let fault = standard.check(&query).expect_err("invalid second step");
    assert!(matches!(fault.error, TypingError::KindMismatch { .. }));
    assert_eq!(
        log.events().last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 1)],
        })
    );

    // A hosted input is already complete when statement checking starts.
    query.hosted.push(HostedRelation {
        name: HostRelationName::from(String::from("tags")),
        columns: vec![HostedColumn {
            name: HostColumnName::from(String::from("tag")),
            kind: HostKind::Text,
        }],
    });
    let hosted_fault = standard
        .check(&query)
        .expect_err("same invalid second step");
    assert_eq!(hosted_fault, fault);
    assert_eq!(
        log.events().last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 2)],
        })
    );
}

#[test]
fn caller_selects_merge_implementation_and_normalization_recorder() {
    let outer = EventLog::default();
    let merge = EventLog::default();
    let normalization = EventLog::default();
    let standard = plan_service(outer.clone(), standard_merge(outer.clone(), outer.clone()));
    let audit = EventLog::default();
    let alternate = plan_service(
        outer.clone(),
        Audited {
            inner: standard_merge(
                IsolatedRecorder(merge.clone()),
                IsolatedRecorder(normalization.clone()),
            ),
            audit: audit.clone(),
        },
    );
    let pack = mixed_pack(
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

fn check_merge(
    service: &impl ryo_plan::lower::interface::LowerServicePort,
    pack: &ryo_plan::lower::types::PackPrograms,
) {
    let plan = service.lower(LowerRequest {
        packs: std::slice::from_ref(pack),
        hosted: &[],
        declared: &[],
        kinds: &alpha_kinds(),
    });
    assert_eq!(plan.rules.len(), 1);
    assert_eq!(plan.unplanned.len(), 1);
    service.logical(&plan, &first_worker_rule(), |_, nodes| {
        let (binding, step) = first_binding_and_step();
        assert_eq!(
            ryo_plan::lower::service::node(&nodes, binding, step),
            ryo_operators::PlanNodeId::from(0_u32)
        );
    });
}

use instrumentation::Instruments as _;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::interface::MergeServicePort;
use ryo_plan::lower::types::MergeKeys;
use ryo_plan::lower::types::{
    Plan, PreparedLogical, RuleEmit, SharedPlanData, SplitRuleSteps, WorkerRule,
};

const AUDIT_PACK: &str = "test.audit.pack";
const AUDIT_GRAPH: &str = "test.audit.graph";

/// Observe actual calls at the selected merge boundary.
struct Audited<S> {
    inner: S,
    audit: EventLog,
}

impl<S: MergeSessions> MergeSessions for Audited<S> {
    fn session(&self) -> impl MergeServicePort {
        Audited {
            inner: self.inner.session(),
            audit: self.audit.clone(),
        }
    }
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
        ordinal: ryo_operators::RuleOrdinal,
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
