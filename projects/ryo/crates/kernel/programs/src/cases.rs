//! Shared unit-test helpers and local collaborator doubles for `ryo_programs`.
use crate::bind::types::{BoundPrograms, BoundStateRef};
use crate::load::errors::RuleRefusal;
use crate::load::interface::LoadServicePort;
use crate::load::types::LinkedLanguage;
use crate::load::types::LoadRequest;
use crate::load::types::LoadedRules;
use crate::load::types::PackSource;
use crate::load::types::RelationSupply;
use crate::load::types::RuleSource;
use crate::load::types::Supply;
use instrumentation::Off;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::EmitSubject;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::PlanRelation;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::DeclaredShape;
use ryo_plan::lower::types::JudgedQuery;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::PackPrograms;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::lower::types::{LogicalInputs, PreparedLogical};
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;

use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::description::types::KindWord;
use ryo_relations::description::types::LanguageName;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::ShapeColumn;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

/// Valid single-rule RyoQL text accepted by [`ryo_ryoql::factory::new`].
pub(crate) const SAMPLE_QUERY: &str =
    "let rows = select * from \"function\";\nemit rows subject \"file\" key(\"span\");";

/// Lock a mutex recovering cleanly from poison.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Assert that recorded refused rule ordinals match the expected sequence.
pub(crate) fn assert_refused_ordinals(actual: &[RuleOrdinal], expected: &[RuleOrdinal]) {
    assert_eq!(actual, expected);
}

/// Build an empty [`QueryModuleCatalog`].
pub(crate) fn empty_catalog() -> QueryModuleCatalog {
    let Ok(cat) = QueryModuleCatalog::try_from(Vec::new()) else {
        panic!("empty catalog");
    };
    cat
}

/// Construct a validated [`RuleId`].
pub(crate) fn rule_id(name: &str) -> RuleId {
    let Ok(id) = RuleId::try_from(WrittenText::from(name.to_owned())) else {
        panic!("invalid rule id: {name}");
    };
    id
}

/// Construct a base [`OperatorCall`] for relation slot `index`.
pub(crate) fn base(index: u32) -> OperatorCall {
    OperatorCall::Base(RelationInput::from(index))
}

/// Minimal two-column shape (`file`, `span`).
pub(crate) fn file_span_shape() -> Shape {
    let col = |name: &str, kind| ShapeColumn {
        name: ColumnName::from(name.to_owned()),
        kind,
    };
    Shape::from(vec![
        col("file", CellKind::File),
        col("span", CellKind::Span),
    ])
}

/// Construct a [`PlanEmit`] pointing at `step` with no key columns.
pub(crate) fn simple_emit(step: StepNumber) -> PlanEmit {
    PlanEmit {
        step,
        subject: EmitSubject::from("file".to_owned()),
        key: Vec::new(),
        subject_column: ColumnNumber::from(0_u32),
    }
}

/// Construct a [`PlanRelation`] with the minimal shape.
pub(crate) fn plan_rel(name: &str, source: RelationSource) -> PlanRelation {
    PlanRelation {
        name: RelationName::from(name.to_owned()),
        source,
        shape: file_span_shape(),
    }
}

/// Construct a [`PlanRelation`] backed by a built-in catalog relation.
pub(crate) fn catalog_rel(rel: Relation) -> PlanRelation {
    plan_rel(
        crate::graph::relations(Off).name(rel).into(),
        RelationSource::Catalog(rel),
    )
}

/// Construct a [`Plan`] indexing all admitted rules.
pub(crate) fn make_plan(
    relations: Vec<PlanRelation>,
    rules: Vec<PlannedRule>,
    unplanned: Vec<UnplannedRule>,
) -> Plan {
    Plan {
        indices: rules
            .iter()
            .enumerate()
            .map(|(ix, it)| (it.rule, Count::from(ix)))
            .collect(),
        relations,
        rules,
        unplanned,
    }
}

/// Construct a file-local [`PlannedRule`] emitting `emit_step`.
pub(crate) fn local_rule(
    rule: RuleOrdinal,
    steps: Vec<OperatorCall>,
    emit_step: usize,
) -> PlannedRule {
    let scopes = vec![StepScope::PerFile; steps.len()];
    PlannedRule {
        rule,
        steps,
        emit: RuleEmit::Written(simple_emit(StepNumber::from(emit_step))),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Construct a single-base [`PlannedRule`] reading `base(rel)` under `cut`.
pub(crate) fn simple_rule(rule: RuleOrdinal, rel: u32, cut: RuleCut) -> PlannedRule {
    let mut planned = local_rule(rule, vec![base(rel)], 0);
    if matches!(cut, RuleCut::ProjectOnly) {
        planned.scopes[0] = StepScope::CrossFile;
    }
    planned.cut = cut;
    planned
}

/// Construct an ordinary unaliased [`WorkerRule`].
pub(crate) fn ordinary_worker(rule: RuleOrdinal, binding: BindingNumber) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding,
        slice: BindingSlice::Ordinary,
    }
}

/// Construct a synthetic `alpha` linked language declaring `alpha-decl`, `beta-decl`, `custom-decl`.
pub(crate) fn sample_language() -> LinkedLanguage {
    let sup = |relation, supply| RelationSupply { relation, supply };
    let decl = |name: &str| DeclaredShape {
        name: RelationName::from(name.to_owned()),
        shape: file_span_shape(),
    };
    let kind = |word: &str| KindWord::from(word.to_owned());
    LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            language: LanguageName::from("alpha".to_owned()),
            kinds: vec![kind("entry"), kind("comment")],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![
            sup(Relation::Function, Supply::Filled),
            sup(Relation::Comment, Supply::Filled),
            sup(Relation::SyntaxTree, Supply::Tree),
        ],
        declares: vec![decl("alpha-decl"), decl("beta-decl"), decl("custom-decl")],
    }
}

/// Record lowering requests while using the selected planner for logical plans and checks.
pub(crate) struct MockLower<L> {
    /// Planner shared by this fixture and all its clones.
    delegate: Arc<L>,
    /// Configured plan returned by `lower`.
    plan: Plan,
    /// Request observations shared with the assertion side of the test.
    trace: Arc<LowerTrace>,
}

/// Recorded input batches from a single planner.
#[derive(Default)]
pub(crate) struct LowerTrace {
    /// Captured `packs` per `lower` call.
    pub packs: Mutex<Vec<Vec<PackPrograms>>>,
    /// Number of merged relation declarations forwarded in each request.
    pub declaration_counts: Mutex<Vec<usize>>,
    /// Captured `rules` per `logical` call.
    pub workers: Mutex<Vec<Vec<WorkerRule>>>,
    /// Count of `judge` calls.
    pub judgments: AtomicUsize,
}

impl<L> Clone for MockLower<L> {
    fn clone(&self) -> Self {
        Self {
            delegate: Arc::clone(&self.delegate),
            plan: self.plan.clone(),
            trace: Arc::clone(&self.trace),
        }
    }
}
impl<L: LowerServicePort> MockLower<L> {
    /// Inspect calls observed on any clone of this fixture.
    pub(crate) fn trace(&self) -> &LowerTrace {
        &self.trace
    }
    /// Create a mock lowerer returning `plan`.
    pub(crate) fn with_plan(delegate: L, plan: Plan) -> Self {
        Self {
            delegate: Arc::new(delegate),
            plan,
            trace: Arc::default(),
        }
    }
    /// Create a mock lowerer returning an empty plan.
    pub(crate) fn empty(delegate: L) -> Self {
        Self::with_plan(delegate, make_plan(Vec::new(), Vec::new(), Vec::new()))
    }
}

impl<L: LowerServicePort> LowerServicePort for MockLower<L> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        lock(&self.trace.packs).push(request.packs.to_vec());
        lock(&self.trace.declaration_counts).push(request.declared.len());
        self.plan.clone()
    }
    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        lock(&self.trace.workers).push(rules.to_vec());
        self.delegate.logical(plan, rules)
    }
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        self.delegate.program(inputs)
    }
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let _prev = self.trace.judgments.fetch_add(1, Ordering::Relaxed);
        self.delegate.judge(query, kinds)
    }
}

/// Controllable [`Prepare`] mock counting calls, optionally interning a word, and serving queued results.
#[derive(Clone, Default)]
pub(crate) struct MockPrepare {
    /// Count of `prepare` calls.
    pub calls: Arc<AtomicUsize>,
    /// Queued scripted results.
    pub answers: Arc<Mutex<VecDeque<Result<PreparedProgram, OperatorFault>>>>,
    /// Optional word to intern on every prepare call.
    pub intern_word: Option<WrittenText>,
}

/// Scripted preparation with the dictionary selected by the fixture.
pub(crate) struct Scripted<D, P> {
    /// Chosen preparation service for requests beyond the scripted answers.
    delegate: P,
    /// Explicit responses and invocation history.
    script: MockPrepare,
    /// Word operations selected with the test kit.
    dictionaries: D,
}
impl MockPrepare {
    /// Install the worker dictionary before the script runs.
    pub(crate) fn bind<D, P>(self, dictionaries: D, delegate: P) -> Scripted<D, P>
    where
        D: InternServicePort,
        P: Prepare,
    {
        Scripted {
            delegate,
            script: self,
            dictionaries,
        }
    }
}
impl<D: InternServicePort, P: Prepare> Prepare for Scripted<D, P> {
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        let _prev = self.script.calls.fetch_add(1, Ordering::Relaxed);
        if let Some(word) = &self.script.intern_word {
            let _id = self
                .dictionaries
                .intern(symbols, TextBytes::from(word.to_string().as_bytes()));
        }
        let response = lock(&self.script.answers).pop_front();
        response.unwrap_or_else(|| self.delegate.prepare(program, kind_words, symbols))
    }
}

/// Run a single-pack load over `names`, `ordinals`, and `languages`.
pub(crate) fn load_pack(
    svc: &impl LoadServicePort,
    names: &[&str],
    ords: &[RuleOrdinal],
    langs: &[LinkedLanguage],
) -> LoadedRules {
    let cat = empty_catalog();
    let text = RuleText::Written(SAMPLE_QUERY.to_owned().into());
    let ids: Vec<RuleId> = names.iter().map(|name| rule_id(name)).collect();
    let rules: Vec<RuleSource<'_>> = ids
        .iter()
        .zip(ords)
        .map(|(rule, &ordinal)| RuleSource {
            rule,
            role: RuleRole::Emits,
            text: &text,
            parameters: &[],
            observes: &[],
            ordinal,
            tables: &[],
        })
        .collect();
    let pack = [PackSource {
        modules: &cat,
        rules: &rules,
    }];
    svc.load(LoadRequest {
        packs: &pack,
        hosted: &[],
        languages: langs,
    })
}

/// Expected outcomes of loads with no accepted plans, in original rule order.
#[derive(Debug)]
pub(crate) enum ExpectedLoad {
    /// No rules to publish.
    Empty,
    /// The specified rule had no emit in its planned catalog.
    MissingEmit(RuleOrdinal),
}

impl PartialEq<ExpectedLoad> for LoadedRules {
    fn eq(&self, other: &ExpectedLoad) -> bool {
        let state = self.programs.0.0.as_ref();
        if !state.admitted.is_empty() || !state.admitted_index.is_empty() {
            return false;
        }
        match other {
            ExpectedLoad::Empty => self.refused.is_empty() && state.refusals.is_empty(),
            ExpectedLoad::MissingEmit(rule) => {
                matches!(self.refused.as_slice(),[entry]
                if entry.rule==*rule && matches!(entry.refusal, RuleRefusal::Plan(PlanError::MissingEmit)))
                    && state.refusals.len() == 1
                    && matches!(
                        state.refusals.get(rule),
                        Some(RuleRefusal::Plan(PlanError::MissingEmit))
                    )
            }
        }
    }
}

/// The only submitted binding was refused before the preparation stage.
#[derive(Debug)]
pub(crate) struct MissingBinding(pub BindingNumber);

impl PartialEq<MissingBinding> for BoundPrograms {
    fn eq(&self, other: &MissingBinding) -> bool {
        let state = BoundStateRef::from(self).0;
        state.refusals.len() == 1
            && matches!(
                state.refusals.get(&other.0),
                Some(RuleRefusal::NoEngineSchema)
            )
            && state.bound_rules.is_empty()
            && state.bound_index.is_empty()
            && state.by_rule.is_empty()
            && state.tail_splits.is_empty()
            && state.nodes.as_ref().is_empty()
    }
}
