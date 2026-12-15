//! Shared unit-test helpers and local collaborator doubles for `ryo_programs`.

use crate::bind::interface::Bind as _;
use crate::bind::service::{BindEnv, BindService};
use crate::bind::types::{BindLanguage, BindRequest, BoundPrograms};

use crate::load::types::{
    LinkedLanguage, LoadRequest, LoadedRules, PackSource, Programs, RelationSupply, RuleSource,
    Supply,
};
use instrumentation::Off;
use ryo_operators::{
    CompareService, KernelsService, LogicalNode, LogicalProgram, OperatorCall,
    OperatorCatalogService, OperatorFault, PlanInput, PlanInputList, Prepare, PrepareService,
    PreparedProgram, RelationInput, RuleOrdinal, StepNumber, StepScope,
};
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerParts,
    lower::errors::PlanError,
    lower::interface::Lower,
    lower::types::{
        BindingNumber, BindingSlice, DeclaredShape, EmitSubject, JudgedQuery, LowerRequest,
        PackPrograms, Plan, PlanEmit, PlanRelation, PlannedRule, RelationSource, RuleEmit, RuleId,
        RuleRole, StepNodes, UnplannedRule, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::Relation,
    description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName},
};
use ryo_ryoql::{
    CheckedQuery, ParseService, QueryModuleCatalog, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Valid single-rule RyoQL text accepted by [`ParseService`].
pub(crate) const SAMPLE_QUERY: &str =
    "let rows = select * from \"function\";\nemit rows subject \"file\" key(\"span\");";

/// Shared test environment implementing syntax, lower, load, and bind environments with `Off`.
pub(crate) struct TestEnv {
    /// Source of relation descriptions.
    pub(crate) catalog: CatalogService,
    /// Operators available for logical merging.
    pub(crate) operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    pub(crate) instruments: Off,
}
impl RyoQlSyntaxEnv for TestEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}
impl ryo_plan::lower::service::LowerEnv for TestEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Off>,
    >;
    type Passes = ryo_plan::passes::service::PassesService<Off>;
    type Partition = ryo_plan::partition::service::PartitionService<Off>;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for TestEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Bind expansion once for all tests that lower real programs.
pub(crate) fn expansion(
    operators: OperatorCatalogService<Off>,
    kit: Off,
) -> <TestEnv as ryo_plan::LowerEnv>::Expand {
    let arguments = ArgumentsService::new(kit);
    let parsers = ParsersService::new(arguments.clone(), kit);
    let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit);
    let calls = OperatorsService::new(arguments.clone(), parsers, text, kit);
    ryo_plan::ExpansionService::new(CatalogService, operators, arguments, calls, kit)
}
/// Bind the selected dictionary operations to the fixture.
pub(crate) struct ServiceEnv<D>(std::marker::PhantomData<D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> BindEnv
    for ServiceEnv<D>
{
    type Dictionaries = D;
    type Lower = MockLower;
    type Prepare = Scripted<D>;
    type Catalog = CatalogService;
    type Instruments = Off;
}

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
    let Ok(cat) = ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new([]) else {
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
        CatalogService.name(rel).into(),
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

/// Build a [`Programs`] admitting every rule in `rules` via [`LoadServicePort`].
pub(crate) fn build_programs(relations: Vec<PlanRelation>, rules: Vec<PlannedRule>) -> Programs {
    let ords: Vec<RuleOrdinal> = rules.iter().map(|rule| rule.rule).collect();
    load_plan(make_plan(relations, rules, Vec::new()), &ords, &[]).programs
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

/// Controllable [`Lower`] mock returning a scripted `Plan` and delegating `logical` to [`LowerService`].
#[derive(Clone)]
pub(crate) struct MockLower {
    /// Configured plan returned by `lower`.
    pub plan: Plan,
    /// Captured `packs` per `lower` call.
    pub lower_calls: Arc<Mutex<Vec<Vec<PackPrograms>>>>,
    /// Number of merged relation declarations forwarded in each request.
    pub declaration_counts: Arc<Mutex<Vec<usize>>>,
    /// Captured `rules` per `logical` call.
    pub logical_calls: Arc<Mutex<Vec<Vec<WorkerRule>>>>,
    /// Count of `judge` calls.
    pub judge_calls: Arc<AtomicUsize>,
}

impl MockLower {
    /// Create a mock lowerer returning `plan`.
    pub(crate) fn with_plan(plan: Plan) -> Self {
        Self {
            plan,
            lower_calls: Arc::default(),
            declaration_counts: Arc::default(),
            logical_calls: Arc::default(),
            judge_calls: Arc::default(),
        }
    }
    /// Create a mock lowerer returning an empty plan.
    pub(crate) fn empty() -> Self {
        Self::with_plan(make_plan(Vec::new(), Vec::new(), Vec::new()))
    }
}

impl Lower for MockLower {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        lock(&self.lower_calls).push(request.packs.to_vec());
        lock(&self.declaration_counts).push(request.declared.len());
        self.plan.clone()
    }
    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        lock(&self.logical_calls).push(rules.to_vec());
        ryo_plan::factory::new(LowerParts {
            sessions: TestEnv {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                instruments: Off,
            },
            expand: expansion(
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                Off,
            ),
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                CompareService::new(ryo_operators::FunctionItems::all(), Off),
                Off,
            ),
            typing: ryo_plan::factory::new((
                CatalogService,
                DescriptionService,
                TermsService,
                ryo_plan::factory::QuerySessions(Off),
            ))
            .typing(),
            passes: ryo_plan::passes::service::PassesService::new(Off),
            partition: ryo_plan::partition::service::PartitionService::new(Off),
            instruments: Off,
        })
        .lower()
        .logical(plan, rules, then)
    }
    fn judge(&self, _q: &CheckedQuery, _k: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        let _prev = self.judge_calls.fetch_add(1, Ordering::Relaxed);
        Err(PlanError::MissingEmit)
    }
}

/// Controllable [`Prepare`] mock counting calls, optionally interning a word, and serving queued results.
#[derive(Clone, Default)]
pub(crate) struct MockPrepare {
    /// Count of `prepare` calls.
    pub calls: Arc<AtomicUsize>,
    /// Queued scripted results.
    pub answers: Arc<Mutex<std::collections::VecDeque<Result<PreparedProgram, OperatorFault>>>>,
    /// Optional word to intern on every prepare call.
    pub intern_word: Option<WrittenText>,
}

/// Scripted preparation with the dictionary selected by the fixture.
pub(crate) struct Scripted<D> {
    /// Explicit responses and invocation history.
    script: MockPrepare,
    /// Word operations selected with the test kit.
    dictionaries: D,
}
impl MockPrepare {
    /// Install the worker dictionary before the script runs.
    pub(crate) fn bind<D>(self, dictionaries: D) -> Scripted<D> {
        Scripted {
            script: self,
            dictionaries,
        }
    }
}
impl<D: ryo_symbols::intern::interface::InternServicePort> Prepare for Scripted<D> {
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        let _prev = self.script.calls.fetch_add(1, Ordering::Relaxed);
        if let Some(word) = &self.script.intern_word {
            let _id = self
                .dictionaries
                .intern(symbols, TextBytes::from(word.to_string().as_bytes()));
        }
        lock(&self.script.answers).pop_front().unwrap_or_else(|| {
            PrepareService::new(
                KernelsService::new(
                    &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                    CompareService::new(ryo_operators::FunctionItems::all(), Off),
                    self.dictionaries.clone(),
                    Off,
                ),
                self.dictionaries.clone(),
                Off,
            )
            .prepare(program, kind_words, symbols)
        })
    }
}

/// Build a [`PreparedProgram`] containing refused faults for every dense ordinal in `rules`.
pub(crate) fn prepared_with_refused_rules(rules: &[RuleOrdinal]) -> PreparedProgram {
    let mut graph = ryo_operators::prepare::service::logical_program();
    let (bad, bad_in) = (base(99), [PlanInput::Relation(RelationInput::from(99_u32))]);
    let nid = ryo_operators::prepare::service::node(
        &mut graph,
        LogicalNode {
            call: &bad,
            inputs: PlanInputList(&bad_in),
            scope: StepScope::PerFile,
        },
    );
    for &rule in rules {
        ryo_operators::prepare::service::emit(&mut graph, rule, nid, ColumnNumber::from(0_u32));
    }
    let Ok(prepared) = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(
        &graph,
        &[],
        &mut ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
    ) else {
        panic!("prepared fault fixture");
    };
    prepared
}

/// Build a [`PreparedProgram`] containing one refused fault at dense ordinal `rule`.
pub(crate) fn prepared_with_refused_rule(rule: RuleOrdinal) -> PreparedProgram {
    prepared_with_refused_rules(&[rule])
}

/// Run a single-pack load over `names`, `ordinals`, and `languages`.
pub(crate) fn load_pack(
    svc: &impl crate::load::interface::LoadServicePort,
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

/// Run a single-pack load with a fresh `LoadServicePort` returning `plan`.
pub(crate) fn load_plan(plan: Plan, ords: &[RuleOrdinal], langs: &[LinkedLanguage]) -> LoadedRules {
    let svc = crate::factory::new(
        ParseService::new(RyoQlSyntaxService::<TestEnv>::new(grammar(), Off), Off),
        MockLower::with_plan(plan),
        MockPrepare::default().bind(ryo_symbols::factory::new(Off)),
        TermsService,
        CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    load_pack(&svc, &vec!["r"; ords.len()], ords, langs)
}

/// Run `BindService::bind` with default mocks and an explicit `prepare` mock.
pub(crate) fn bind_with(
    loaded: &Programs,
    language: BindLanguage<'_>,
    bindings: &[WorkerRule],
    prepare: MockPrepare,
) -> BoundPrograms {
    BindService::<ServiceEnv<_>>::new(
        MockLower::empty(),
        prepare.bind(ryo_symbols::factory::new(Off)),
        CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    )
    .bind(
        loaded,
        BindRequest {
            language,
            bindings,
            kind_words: &[],
        },
        &mut ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
    )
}

/// Wire the grammar for this fixture.
pub(crate) const fn grammar() -> <TestEnv as RyoQlSyntaxEnv>::Documents {
    ryo_ryoql::ProgramTextService::new(
        ryo_ryoql::ProgramLineService::new(
            ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
            ryo_ryoql::QueryTokensService::new(Off),
            Off,
        ),
        ryo_ryoql::ProgramIdentityService::new(Off),
        Off,
    )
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
        use crate::load::types::RuleRefusal;

        let state = self.programs.as_ref();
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
