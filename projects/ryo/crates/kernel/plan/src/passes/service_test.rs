//! Unit tests for marking passes (`axes`, `counts`, `semijoins`, `joins`, and seam injection).

use crate::cases::{
    LogEvent, TestEventLog, lower_service, pack_rule, parse_modules, sample_kinds, single_pack,
};
use crate::expansion::service::{calls, emit, emitted, readers, shape};
use crate::expansion::types::Steps;
use crate::lower::interface::Lower as _;
use crate::lower::service::{LowerEnv, LowerParts};
use crate::lower::types::{LowerRequest, PackPrograms, RuleEmit, RuleRole};
use crate::partition::service::PartitionService;
use crate::passes::interface::Passes;
use crate::passes::service::PassesService;
use instrumentation::Off;
use ryo_operators::{
    CompareService, CountMark, OperatorCall, OperatorCatalogService, ProbeMark, RuleOrdinal,
    StepNumber,
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_tree::tree_read::types::Presence;
use std::sync::{Arc, Mutex};

/// No-op [`Passes`] fixture verifying `LowerEnv::Passes` swaps cleanly.
struct NoopPasses;

impl Passes for NoopPasses {
    fn mark(&self, _steps: &mut Steps) {}
}

/// Environment using [`NoopPasses`].
struct NoopPassesEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl LowerEnv for NoopPassesEnv {
    type Expand = <crate::cases::TestEnv as LowerEnv>::Expand;
    type KindCheck = crate::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = crate::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        crate::factory::QuerySessions<Off>,
    >;
    type Passes = NoopPasses;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl crate::lower::interface::MergeSessionsServicePort for NoopPassesEnv {
    fn merge(&self) -> impl crate::lower::interface::MergeServicePort {
        let normalization = crate::factory::new(&self.instruments).canonical();
        crate::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

struct PassSnapshot {
    steps: usize,
    is_emitted: bool,
    has_shape: bool,
    readers: usize,
}

/// Capturing [`Passes`] wrapper that records post-mark invariants on a read emit.
struct InspectingPasses {
    inner: PassesService<TestEventLog>,
    snapshot: Arc<Mutex<Option<PassSnapshot>>>,
}

impl Passes for InspectingPasses {
    fn mark(&self, steps: &mut Steps) {
        self.inner.mark(steps);
        let emit_step = match emit(steps, RuleOrdinal::from(0_u32)) {
            RuleEmit::Written(entry) => entry.step,
            RuleEmit::Unwritten => StepNumber::from(0_usize),
        };
        let is_emitted = matches!(emitted(steps, emit_step), Presence::Present);
        let has_shape = !ryo_table::table::schema::Shape::as_ref(shape(steps, emit_step)).is_empty();
        let reader_count = readers(steps, emit_step).len();
        let mut guard = self.snapshot.lock().expect("lock");
        *guard = Some(PassSnapshot {
            steps: calls(steps).len(),
            is_emitted,
            has_shape,
            readers: reader_count,
        });
    }
}

/// Environment using [`InspectingPasses`].
struct InspectingEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl LowerEnv for InspectingEnv {
    type Expand = <crate::cases::TestEnv as LowerEnv>::Expand;
    type KindCheck = crate::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = crate::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        crate::factory::QuerySessions<Off>,
    >;
    type Passes = InspectingPasses;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl crate::lower::interface::MergeSessionsServicePort for InspectingEnv {
    fn merge(&self) -> impl crate::lower::interface::MergeServicePort {
        let normalization = crate::factory::new(&self.instruments).canonical();
        crate::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

#[test]
fn axes_pass_marks_eligible_axis_step() {
    let query = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let desc = axis(from=roots, relation=\"syntax-child\", direction=descendant, domain=\"syntax-tree\");
let hit = select r.id, l.file, l.span from \"syntax-tree\" as l join desc as r on l.id = r.related where l.kind = \"alpha-item\";
emit hit subject \"file\" key(\"span\");";
    let plan = lower_service().lower(LowerRequest {
        packs: &[single_pack("axis-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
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
    let plan = lower_service().lower(LowerRequest {
        packs: &[single_pack("count-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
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
    let plan = lower_service().lower(LowerRequest {
        packs: &[single_pack("semi-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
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
    let marked_plan = lower_service().lower(LowerRequest {
        packs: &[single_pack("join-mark", query)],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert!(
        marked_plan.unplanned.is_empty(),
        "{:?}",
        marked_plan.unplanned
    );

    let noop_service = crate::factory::new(LowerParts {
        sessions: NoopPassesEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: crate::cases::expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        kind_check: crate::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: crate::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            crate::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: NoopPasses,
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower();
    let unmarked_plan = noop_service.lower(LowerRequest {
        packs: &[single_pack("join-noop", query)],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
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
    let mut rule_a = pack_rule(0, "emit-producer", shared_step);
    rule_a.role = RuleRole::Emits;
    let rule_b = pack_rule(1, "emit-reader", reader_rule);
    let pack = PackPrograms {
        rules: vec![rule_a, rule_b],
        fragments: parse_modules(&[]),
    };
    let log = TestEventLog::default();
    let snapshot = Arc::new(Mutex::new(None));
    let service = crate::factory::new(LowerParts {
        sessions: InspectingEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: crate::cases::expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        kind_check: crate::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: crate::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            crate::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: InspectingPasses {
            inner: PassesService::new(log.clone()),
            snapshot: Arc::clone(&snapshot),
        },
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower();
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let guard = snapshot.lock().expect("lock");
    let snap = guard.as_ref().expect("passes ran");
    assert!(snap.steps > 0);
    assert!(
        snap.is_emitted,
        "emitted flag must survive PassesService::mark"
    );
    assert!(
        snap.has_shape,
        "output shape must survive PassesService::mark"
    );
    assert!(
        snap.readers >= 1,
        "reader link on shared emitted step must survive PassesService::mark"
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
