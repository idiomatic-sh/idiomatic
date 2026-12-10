//! Unit tests for `LoadService` orchestration, `Programs` sharing, immutability, and points.

use super::interface::Load as _;
use super::service::{
    LoadEnv, LoadService, absent_word, admission, bases, coverage, cut, plan, programs, symbols,
};
use super::types::{LoadRequest, Programs, ProgramsPoint};
use crate::bind::interface::Bind as _;
use crate::bind::service::{BindEnv, BindService};
use crate::bind::types::{BindLanguage, BindRequest};
use crate::cases::{
    MockLower, MockPrepare, TestEnv, base, catalog_rel, load_pack, load_plan, local_rule, lock,
    make_plan, ordinary_worker, prepared_with_refused_rule, rule_id, sample_language, simple_rule,
};
use instrumentation::{
    Instruments, MeasurementCount, Off, OutcomeName, PointName, count_literal, outcome_literal,
};
use ryo_operators::{
    AliasName, OperatorCall, PreparedProgram, RelationInput, RuleOrdinal, SelectArguments,
    SelectSource, SelectedColumns, SourceAlias, StepNumber, StepScope,
};
use ryo_plan::{
    BindingNumber, BindingSlice, PlanError, PlanRelation, RelationSource, RuleCut, UnplannedRule,
};
use ryo_relations::{CatalogService, Relation, RelationName, TermsService};
use ryo_symbols::{FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextLookup};
use ryo_table::{CellKind, ColumnName, Count, Shape, ShapeColumn};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Recorded instrumentation event for `load_enters_its_points`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Span entry.
    Enter(PointName),
    /// Span exit with reported counts.
    Leave(PointName, Vec<MeasurementCount>),
    /// Typed outcome recorded at a point.
    Outcome(PointName, OutcomeName),
}

/// Local [`Instruments`] recorder.
#[derive(Clone, Default)]
struct EventKit(Arc<Mutex<Vec<Event>>>);

impl Instruments for EventKit {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        lock(&self.0).push(Event::Enter(point));
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        lock(&self.0).push(Event::Leave(start, counts.to_vec()));
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        lock(&self.0).push(Event::Outcome(point, outcome));
    }
}

/// Recording test environment wiring [`EventKit`].
struct RecordingEnv;
impl LoadEnv for RecordingEnv {
    type Parse = ryo_ryoql::ParseService<ryo_ryoql::SyntaxService<TestEnv>, Off>;
    type Lower = MockLower;
    type Prepare = MockPrepare;
    type Terms = TermsService;
    type Instruments = EventKit;
}
impl BindEnv for RecordingEnv {
    type Lower = MockLower;
    type Prepare = MockPrepare;
    type Catalog = CatalogService;
    type Instruments = EventKit;
}

/// Construct a [`LoadService`] wired to `TestEnv` with explicit `lower` and `prepare`.
fn load_svc(lower: MockLower, prepare: MockPrepare) -> LoadService<TestEnv> {
    let parse = ryo_ryoql::ParseService::new(ryo_ryoql::SyntaxService::<TestEnv>::new(Off), Off);
    LoadService::new(parse, lower, prepare, TermsService, Off)
}

#[test]
fn programs_constructor_exposes_symbols_and_absent() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let empty = dict.intern(TextBytes::from(&b""[..]));
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let frozen = ryo_symbols::intern::service::freeze(dict);
    let loaded = programs(frozen, absent, Vec::new(), Vec::new());
    assert_eq!(absent_word(&loaded), absent);
    assert_eq!(
        symbols(&loaded).find(TextBytes::from(&b""[..])),
        TextLookup::Found(empty)
    );
}

#[test]
fn succeeds() {
    let ord = RuleOrdinal::from(7_u32);
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    assert!(
        load_pack(&svc, &["named-rule"], &[ord], &[])
            .refused
            .is_empty()
    );
    assert_eq!(
        lock(&lower.lower_calls)[0][0].rules[0].rule,
        rule_id("named-rule")
    );
}

#[test]
fn distinct_rules_compile() {
    let ords = [RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)];
    let rules = vec![
        simple_rule(ords[0], 0, RuleCut::FileLocal),
        simple_rule(ords[1], 0, RuleCut::FileLocal),
    ];
    let loaded = load_plan(
        make_plan(vec![catalog_rel(Relation::Function)], rules, Vec::new()),
        &ords,
        &[],
    );
    assert!(loaded.refused.is_empty());
    assert!(matches!(cut(&loaded.programs, ords[0]), RuleCut::FileLocal));
    assert!(matches!(cut(&loaded.programs, ords[1]), RuleCut::FileLocal));
}

#[test]
fn an_empty_request_is_prepared() {
    let lower = MockLower::empty();
    let svc = load_svc(lower.clone(), MockPrepare::default());
    let loaded = svc.load(LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    });
    assert!(loaded.refused.is_empty() && lock(&lower.lower_calls).is_empty());
    assert!(u64::from(symbols(&loaded.programs).count()) >= 4);
}

#[test]
fn lowerable_typed_fault_runs() {
    let ord = RuleOrdinal::from(0_u32);
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    assert!(
        load_pack(&svc, &["typed-fault"], &[ord], &[])
            .refused
            .is_empty()
    );
    assert_eq!(lower.judge_calls.load(Ordering::Relaxed), 0);
}

#[test]
fn load_accepts_a_rule_set() {
    let ords = [0_u32, 1, 2].map(RuleOrdinal::from);
    let rules = ords
        .iter()
        .map(|&ord| simple_rule(ord, 0, RuleCut::FileLocal))
        .collect();
    let plan_data = make_plan(vec![catalog_rel(Relation::Function)], rules, Vec::new());
    assert!(load_plan(plan_data, &ords, &[]).refused.is_empty());
}

#[test]
fn programs_is_send_sync_and_shares() {
    fn assert_send_sync<T>()
    where
        T: Send + Sync,
    {
    }
    assert_send_sync::<Programs>();
    let svc = load_svc(MockLower::empty(), MockPrepare::default());
    let loaded = svc.load(LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    });
    let cloned = loaded.programs.clone();
    assert!(std::ptr::eq(symbols(&loaded.programs), symbols(&cloned)));
    assert_eq!(absent_word(&loaded.programs), absent_word(&cloned));
}

#[test]
fn nothing_changes_after_load() {
    let ord = RuleOrdinal::from(0_u32);
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    let loaded = load_pack(&svc, &["immutable"], &[ord], &[]);
    let before = (
        symbols(&loaded.programs).count(),
        absent_word(&loaded.programs),
        *admission(&loaded.programs, ord),
        bases(&loaded.programs, ord).to_vec(),
    );
    let binder = BindService::<TestEnv>::new(lower, MockPrepare::default(), CatalogService, Off);
    let worker = [ordinary_worker(ord, BindingNumber(Count::from(0_usize)))];
    let lang = sample_language();
    for language in [BindLanguage::Claimed(&lang), BindLanguage::Unclaimed] {
        let req = BindRequest {
            language,
            bindings: &worker,
            kind_words: &[],
        };
        let mut dict = ryo_symbols::intern::service::seeded(symbols(&loaded.programs));
        let _bound = binder.bind(&loaded.programs, req, &mut dict);
    }
    assert_eq!(
        (
            symbols(&loaded.programs).count(),
            absent_word(&loaded.programs),
            *admission(&loaded.programs, ord)
        ),
        (before.0, before.1, before.2)
    );
    assert_eq!(bases(&loaded.programs, ord), before.3.as_slice());
    assert_eq!(
        coverage(&loaded.programs, ord, BindingSlice::Ordinary).emit,
        StepScope::PerFile
    );
}

#[test]
fn load_enters_its_points() {
    let kit = EventKit::default();
    let [o0, o1, o2] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let lower = MockLower::with_plan(make_plan(
        vec![
            catalog_rel(Relation::Function),
            catalog_rel(Relation::PackageDependency),
        ],
        vec![
            simple_rule(o0, 0, RuleCut::FileLocal),
            simple_rule(o1, 1, RuleCut::FileLocal),
        ],
        vec![UnplannedRule {
            rule: o2,
            reason: PlanError::MissingEmit,
        }],
    ));
    let prepare = MockPrepare::default();
    lock(&prepare.answers).extend([
        Ok(PreparedProgram::default()),
        Ok(PreparedProgram::default()),
        Ok(prepared_with_refused_rule(RuleOrdinal::from(1_u32))),
    ]);
    let svc = LoadService::<RecordingEnv>::new(
        ryo_ryoql::ParseService::new(ryo_ryoql::SyntaxService::<TestEnv>::new(Off), Off),
        lower.clone(),
        prepare.clone(),
        TermsService,
        kit.clone(),
    );
    let loaded = load_pack(&svc, &["r0", "r1", "r2"], &[o0, o1, o2], &[]);
    let lang = sample_language();
    let workers = [
        ordinary_worker(o0, BindingNumber(Count::from(0_usize))),
        ordinary_worker(o1, BindingNumber(Count::from(1_usize))),
        ordinary_worker(o0, BindingNumber(Count::from(2_usize))),
    ];
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let mut dict = ryo_symbols::intern::service::seeded(symbols(&loaded.programs));
    let _bound = BindService::<RecordingEnv>::new(lower, prepare, CatalogService, kit.clone())
        .bind(&loaded.programs, req, &mut dict);
    let events = lock(&kit.0).clone();
    for (pt, expected_count) in [
        (ProgramsPoint::Load, 1_usize),
        (ProgramsPoint::LoadParse, 1),
        (ProgramsPoint::LoadLower, 1),
        (ProgramsPoint::LoadAssemble, 1),
        (ProgramsPoint::Bind, 1),
        (ProgramsPoint::BindRule, 3),
    ] {
        let name: PointName = pt.into();
        assert_eq!(
            events
                .iter()
                .filter(|ev| *ev == &Event::Enter(name))
                .count(),
            expected_count
        );
        assert_eq!(
            events
                .iter()
                .filter(|ev| matches!(ev, Event::Leave(pt_name, _) if *pt_name == name))
                .count(),
            expected_count
        );
    }
    let mc = |name, value: u64| MeasurementCount {
        name: count_literal(name),
        value: value.into(),
    };
    assert!(events.contains(&Event::Leave(
        ProgramsPoint::Load.into(),
        vec![mc(b"rows_in", 3), mc(b"rows_out", 2)],
    )));
    let out = |pt: ProgramsPoint, outcome| {
        events
            .iter()
            .filter(|ev| *ev == &Event::Outcome(pt.into(), outcome))
            .count()
    };
    let (acc, ref_) = (outcome_literal(b"accepted"), outcome_literal(b"refused"));
    assert_eq!(
        (
            out(ProgramsPoint::LoadAssemble, acc),
            out(ProgramsPoint::LoadAssemble, ref_)
        ),
        (2, 1)
    );
    assert_eq!(
        (
            out(ProgramsPoint::BindRule, acc),
            out(ProgramsPoint::BindRule, ref_)
        ),
        (1, 2)
    );
}

#[test]
fn keyless_join_loads() {
    let ord = RuleOrdinal::from(3_u32);
    let src = |step, alias: &str| SelectSource {
        step: StepNumber::from(step),
        alias: SourceAlias::Written(AliasName::from(alias.to_owned())),
    };
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![src(0_usize, "left"), src(1_usize, "right")],
        columns: SelectedColumns::All,
        condition: ryo_operators::RowCondition::Every,
        probe: ryo_operators::ProbeMark::Unmarked,
        count: ryo_operators::CountMark::Unmarked,
    });
    let planned = local_rule(ord, vec![base(0), base(1), select], 2);
    let prepare = MockPrepare::default();
    lock(&prepare.answers).push_back(Ok(PreparedProgram::default()));
    let rels = vec![
        catalog_rel(Relation::Function),
        catalog_rel(Relation::Comment),
    ];
    let svc = load_svc(
        MockLower::with_plan(make_plan(rels, vec![planned], Vec::new())),
        prepare,
    );
    let loaded = load_pack(&svc, &["keyless-join"], &[ord], &[]);
    assert!(loaded.refused.is_empty());
    assert_eq!(bases(&loaded.programs, ord).len(), 2);
    let _p = plan(&loaded.programs, ord);
}

#[test]
fn definition_of_65_columns_loads() {
    let ord = RuleOrdinal::from(8_u32);
    let cols: Vec<_> = (0_usize..65)
        .map(|col| ShapeColumn {
            name: ColumnName::from(format!("col_{col}")),
            kind: CellKind::Number,
        })
        .collect();
    let wide = PlanRelation {
        name: RelationName::from("wide-def".to_owned()),
        source: RelationSource::Declared,
        shape: Shape::from(cols),
    };
    let plan_data = make_plan(
        vec![wide],
        vec![simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let loaded = load_plan(plan_data, &[ord], &[]);
    assert!(loaded.refused.is_empty());
    assert_eq!(bases(&loaded.programs, ord)[0].name.as_ref(), "wide-def");
}

#[test]
fn multi_rule_pack_preserves_pack_wide_relation_input_on_program_base() {
    let ord0 = RuleOrdinal::from(0_u32);
    let ord1 = RuleOrdinal::from(1_u32);
    let rels = vec![
        catalog_rel(Relation::SyntaxTree),
        catalog_rel(Relation::Reference),
        catalog_rel(Relation::ManifestDiagnostic),
    ];
    let join_two = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: SourceAlias::Written(AliasName::from("r".to_owned())),
            },
        ],
        columns: SelectedColumns::All,
        condition: ryo_operators::RowCondition::Every,
        probe: ryo_operators::ProbeMark::Unmarked,
        count: ryo_operators::CountMark::Unmarked,
    });
    let rule0 = local_rule(ord0, vec![base(0), base(1), join_two], 2);
    let rule1 = simple_rule(ord1, 2, RuleCut::ProjectOnly);
    let plan_data = make_plan(rels, vec![rule0, rule1], Vec::new());
    let loaded = load_plan(plan_data, &[ord0, ord1], &[]);
    assert!(loaded.refused.is_empty());

    let bases0 = bases(&loaded.programs, ord0);
    assert_eq!(bases0.len(), 2);
    assert_eq!(bases0[0].input, RelationInput::from(0_u32));
    assert_eq!(bases0[1].input, RelationInput::from(1_u32));

    let bases1 = bases(&loaded.programs, ord1);
    assert_eq!(bases1.len(), 1);
    assert_eq!(bases1[0].name.as_ref(), "manifest-diagnostic");
    assert_eq!(
        bases1[0].input,
        RelationInput::from(2_u32),
        "ProjectOnly rule base must retain its pack-wide RelationInput(2), not local index 0"
    );
}
