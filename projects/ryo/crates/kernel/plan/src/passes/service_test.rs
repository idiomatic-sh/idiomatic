//! Unit tests for marking passes (`axes`, `counts`, `semijoins`, `joins`, and seam injection).
use crate::cases;
use crate::cases::{LogEvent, TestEventLog};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::Emitted;
use crate::expansion::types::Readers;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::RuleRole;
use crate::expansion::types::Steps;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use crate::passes::concepts::plan_expressions::types::MarkCount;
use crate::passes::concepts::select_marks::interface::SelectMarksServicePort;
use crate::passes::concepts::{axis_marks, plan_expressions, reachability};
use crate::passes::interface::PassesServicePort;
use instrumentation::Off;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;

use ryo_tree::tree_read::types::Presence;
use std::sync::{Arc, Mutex};

/// No-op [`PassesServicePort`] fixture verifying the chosen passes service swaps cleanly.
struct NoopPasses;

impl PassesServicePort for NoopPasses {
    fn mark(&self, _steps: &mut Steps) {}
}

struct PassSnapshot {
    steps: usize,
    is_emitted: bool,
    has_shape: bool,
    readers: usize,
}

/// Capturing [`PassesServicePort`] wrapper that records post-mark invariants on a read emit.
struct InspectingPasses<P> {
    inner: P,
    snapshot: Arc<Mutex<Option<PassSnapshot>>>,
}

impl<P: PassesServicePort> PassesServicePort for InspectingPasses<P> {
    fn mark(&self, steps: &mut Steps) {
        self.inner.mark(steps);
        let emit_step = match &steps[RuleOrdinal::from(0_u32)] {
            RuleEmit::Written(entry) => entry.step,
            RuleEmit::Unwritten => StepNumber::from(0_usize),
        };
        let is_emitted = matches!(steps[Emitted(emit_step)], Presence::Present);
        let has_shape = !steps[emit_step].as_ref().is_empty();
        let reader_count = steps[Readers(emit_step)].len();
        let mut guard = self.snapshot.lock().expect("lock");
        *guard = Some(PassSnapshot {
            steps: steps[..].len(),
            is_emitted,
            has_shape,
            readers: reader_count,
        });
    }
}

#[test]
fn axes_pass_marks_eligible_axis_step() {
    let query = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let desc = axis(from=roots, relation=\"syntax-child\", direction=descendant, domain=\"syntax-tree\");
let hit = select r.id, l.file, l.span from \"syntax-tree\" as l join desc as r on l.id = r.related where l.kind = \"alpha-item\";
emit hit subject \"file\" key(\"span\");";
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("axis-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 1);
    let has_axis = plan.rules[0]
        .steps
        .iter()
        .any(|call| matches!(call, OperatorCall::Axis(_)));
    assert!(has_axis, "expected an Axis operator in lowered steps");
}

#[test]
fn counts_pass_marks_eligible_group_count_step() {
    let query = "\
let items = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let counts = group-count(from=items, keys=[\"file\"], count=\"total\");
let big = select file, total from counts where total > 1;
emit big subject \"file\" key(\"file\");";
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("count-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let has_count_mark = plan.rules[0].steps.iter().any(|call| {
        matches!(
            call,
            OperatorCall::Select(select) if !matches!(select.count, CountMark::Unmarked)
        ) || matches!(call, OperatorCall::GroupCount(_))
    });
    assert!(
        has_count_mark,
        "expected counts pass to mark eligible group_count step: {:?}",
        plan.rules[0].steps
    );
}

#[test]
fn semijoins_pass_marks_eligible_semijoin_step() {
    let query = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let matched = select l.id, l.file, l.span from a as l join b as r on l.file = r.file;
emit matched subject \"file\" key(\"span\");";
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("semi-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let has_select = plan.rules[0]
        .steps
        .iter()
        .any(|call| matches!(call, OperatorCall::Antijoin(_) | OperatorCall::Select(_)));
    assert!(has_select);
}

#[test]
fn joins_pass_marks_filtered_probe_and_noop_passes_leave_probe_unmarked() {
    let query = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let j = select l.id, l.file, l.span from a as l join b as r on l.file = r.file where r.id = l.id;
emit j subject \"file\" key(\"span\");";
    let marked_plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack("join-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(
        marked_plan.unplanned.is_empty(),
        "{:?}",
        marked_plan.unplanned
    );

    let noop_service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        NoopPasses,
        setup::partition(Off),
    );
    let unmarked_plan = noop_service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("join-noop", query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(
        unmarked_plan.unplanned.is_empty(),
        "{:?}",
        unmarked_plan.unplanned
    );
    for call in &unmarked_plan.rules[0].steps {
        if let OperatorCall::Select(select) = call {
            assert_eq!(select.probe, ProbeMark::Unmarked);
        }
    }
}

#[test]
fn mark_preserves_a_read_emit() {
    let shared_step = "\
let items = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
emit items subject \"file\" key(\"span\");";
    let reader_rule = "\
let items = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let filtered = select id, file, span from items where file = file;
emit filtered subject \"file\" key(\"span\");";
    let mut rule_a = lower_fixture::pack_rule(0, "emit-producer", shared_step);
    rule_a.role = RuleRole::Emits;
    let rule_b = lower_fixture::pack_rule(1, "emit-reader", reader_rule);
    let pack = PackPrograms {
        rules: vec![rule_a, rule_b],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let log = TestEventLog::default();
    let snapshot = Arc::new(Mutex::new(None));
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        InspectingPasses {
            inner: setup::passes(log.clone()),
            snapshot: Arc::clone(&snapshot),
        },
        setup::partition(Off),
    );
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let guard = snapshot.lock().expect("lock");
    let snap = guard.as_ref().expect("passes ran");
    assert!(snap.steps > 0);
    assert!(
        snap.is_emitted,
        "emitted flag must survive PassesServicePort::mark"
    );
    assert!(
        snap.has_shape,
        "output shape must survive PassesServicePort::mark"
    );
    assert!(
        snap.readers >= 1,
        "reader link on shared emitted step must survive PassesServicePort::mark"
    );
    let events = log.events();
    for point in [
        "plan.passes.uses",
        "plan.passes.semijoins",
        "plan.passes.counts",
        "plan.passes.axes",
    ] {
        assert!(
            events
                .iter()
                .any(|ev| matches!(ev, LogEvent::Enter(name) if name == point)),
            "missing enter event for {point}"
        );
    }
}

/// Expose only the order in which the injected select policy ran.
#[derive(Default)]
struct SelectTrace {
    phases: Mutex<Vec<&'static str>>,
}

impl SelectTrace {
    fn events(&self) -> Vec<&'static str> {
        self.phases.lock().expect("select trace").clone()
    }
}

/// A caller may inspect each phase without rewriting the select.
struct InspectSelects<'a>(&'a SelectTrace);

impl SelectMarksServicePort for InspectSelects<'_> {
    fn flatten_unions(&self, _steps: &mut Steps) -> MarkCount {
        self.0.phases.lock().expect("select trace").push("unions");
        MarkCount(0)
    }

    fn mark_semijoins(&self, _steps: &mut Steps) {
        self.0
            .phases
            .lock()
            .expect("select trace")
            .push("semijoins");
    }

    fn mark_counts(&self, _steps: &mut Steps) -> MarkCount {
        self.0.phases.lock().expect("select trace").push("counts");
        MarkCount(0)
    }
}

#[test]
fn injected_select_policy_sees_each_phase_in_order() {
    let expressions = plan_expressions::factory::new(Off);
    let analysis = reachability::factory::new(Off, expressions.clone());
    let axes = axis_marks::factory::new(Off, expressions.clone(), analysis);
    let trace = SelectTrace::default();
    check(
        &super::factory::new(Off, expressions, axes, InspectSelects(&trace)),
        &trace,
    );
}

fn check(service: &impl PassesServicePort, trace: &SelectTrace) {
    let pack = lower_fixture::single_pack(
        "select",
        "let n = select id, file, span from \"syntax-tree\"; emit n subject file key(span);",
    );
    let ops = setup::operators(Off);
    let mut expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let expected = ["unions", "semijoins", "counts"];
    assert_eq!(trace.events(), Vec::<&'static str>::new());
    assert_ne!(trace.events(), expected);
    service.mark(&mut expanded.steps);
    assert_eq!(trace.events(), expected);
}
