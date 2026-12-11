//! Tests for `ScreenService`, shared preparation, two-pass screening, and outcome recording.

use super::concepts::clauses::service::ClausesService;
use super::concepts::clauses::types::{
    BindingClausePlan, ClauseTable, CutStatus, EarlyRetireEligibility, UnsatisfiableFlag,
};
use super::concepts::compile::types::{BindingWitnessPlan, NEED_EMPTY, RootIndex, WitnessProgram};
use super::concepts::cost::service::PriceService;
use super::concepts::evaluate::service::WitnessRunService;
use super::interface::{Screen as _, ScreenFile};
use super::service::{ScreenEnv, ScreenParts, ScreenService};
use super::types::{
    Availability, Completeness, DomainDemand, Facts, Numbering, Offered, ParseRecovery,
    PositionWords, ProjectionCoverage, RelationOffer, RowsKnown, ScreenLanguage,
    ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens, Verdict, WordMatch,
    WordScan,
};
use crate::scan::service_test::fake_store::{Store, TestTable};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::FxHashMap;
use ryo_language::{ByteSlice, IdentifierTest, LanguageNumber, SourcePath, SourceWords, WordForm};
use ryo_operators::{
    AntijoinArguments, BoundObservationPlace, CapturePath, Comparator, CompareService, CountMark,
    Demand, ExpressionColumn, ExpressionPair, FactRows, FieldWords, FileBuffers, FrontierPlace,
    Function, FunctionCall, HeldRows, HostedNumber, InputNumber, KernelsService, LiteralText,
    NativeExtent, NodeRows, OpenFileBytes, OperatorCall, OperatorCatalogService, OperatorFault,
    PlanConstant, PlanExpression, PlanInputs, Prepare as _, PrepareService, ProbeMark,
    ProjectArguments, RelationInput, RenderOutcome, RenderRequest, RenderRows, Resources,
    RowComparison, RowCondition, RuleOrdinal, Run as _, RunPhase, RunService, SelectArguments,
    SelectSource, SelectedColumns, SourceAlias, StepNumber, StepScope, StopsService, TextCarriage,
    WithheldInput,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    BindingNumber, BindingSlice, EmitSubject, Lower as _, LowerService, Plan, PlanEmit,
    PlanRelation, PlannedRule, RelationSource, RuleCut, RuleEmit, RuleSlice, WorkerRule,
};
use ryo_programs::{
    Admission, AdmittedRule, BindEntry, BoundEmit, BoundPrograms, BoundRule, HostFiles,
    HostSlicing, InputSource, InventoryNeed, LayoutUse, LoadEntry, Programs, RuleReads, TreeNeed,
};
use ryo_relations::{
    Catalog as _, CatalogService, Cells as _, CellsService, DescriptionService, Expansions,
    Relation, TermsService, Value,
};
use ryo_symbols::{
    Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId, TextLookup,
};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead, Count, NameText, Offset, RowCount,
    RowNumber, Shape, ShapeColumn, StoredRead, TableColumns, WorkerShare,
};
use ryo_tree::{FileTree, KindBits, NO_FIELD, Presence, TreeRead as _, TreeWrite as _};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// Recording `Instruments` double checking balanced enter/leave pairs and outcomes.
#[derive(Clone, Debug, Default)]
struct RecordingKit {
    events: Arc<Mutex<Vec<String>>>,
    outcomes: Arc<Mutex<Vec<String>>>,
}

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let name: &'static str = point.into();
        if let Ok(mut log) = self.events.lock() {
            log.push(format!("enter:{name}"));
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let name: &'static str = start.into();
        if let Ok(mut log) = self.events.lock() {
            log.push(format!("leave:{name}"));
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let point_name: &'static str = point.into();
        let outcome_name: &'static str = outcome.into();
        if let Ok(mut log) = self.outcomes.lock() {
            log.push(format!("{point_name}:{outcome_name}"));
        }
    }
}

struct TestEnv;
impl ScreenEnv for TestEnv {
    type Price = PriceService<RecordingKit>;
    type Clauses = ClausesService<RecordingKit>;
    type WitnessRun = WitnessRunService<RecordingKit>;
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = RecordingKit;
}

#[derive(Clone, Copy)]
struct BlankReader;
#[derive(Clone, Copy)]
struct BlankCursor;
impl ColumnRead for BlankCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}
impl StoredRead for BlankReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl TableColumns for BlankReader {
    type Cursor<'c> = BlankCursor;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        BlankCursor
    }
}

struct BlankFile {
    tree: FileTree,
}

impl ScreenFile for BlankFile {
    type Tree = FileTree;
    type Reader<'r> = BlankReader;

    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(b"".as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/empty.ext")
    }
    fn parse(&self) -> ParseRecovery {
        ParseRecovery::Whole
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::NotProjected
    }
    fn complete(&self) -> Completeness {
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        }
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        RowsKnown::NoRows
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        Facts::Rows(BlankReader)
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        _test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        _word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        test(TextBytes::from(b"".as_slice()))
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, _spelling: TextBytes<'_>) -> TextLookup {
        TextLookup::Missing
    }
    fn projection_domain(&self, _binding: BindingNumber, _place: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

fn make_service(kit: &RecordingKit) -> ScreenService<TestEnv> {
    ScreenService::<TestEnv>::new(ScreenParts {
        price: PriceService::new(kit.clone()),
        clauses: ClausesService::new(kit.clone()),
        witness_run: WitnessRunService::new(kit.clone()),
        compare: CompareService::new(Off),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        instruments: kit.clone(),
    })
}

#[test]
fn prepare_empty_admissions_returns_empty_screens_and_balances_points() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let mut load_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = load_dict.reserve(TextBytes::from(b"".as_slice()));
    let frozen = ryo_symbols::intern::service::freeze(load_dict);
    let mut owner_dict = ryo_symbols::intern::service::layer(&frozen);
    let programs = ryo_programs::programs(frozen, absent, Vec::new(), Vec::<LoadEntry>::new());
    let bound = ryo_programs::bound_programs(
        ryo_operators::PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        Vec::new(),
        Vec::<BindEntry>::new(),
    );
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[],
        ScreenTarget::Unclaimed,
        &mut owner_dict,
    );
    assert!(
        screens.asked_first().is_empty(),
        "empty admission must have empty asked_first"
    );
    assert_eq!(
        screens.requirement_programs(),
        Count::from(0_usize),
        "empty admission must insert zero requirement programs"
    );
    assert!(
        screens
            .tree_needs(BindingNumber(Count::from(0_usize)))
            .is_empty(),
        "empty screens must report empty tree_needs"
    );

    let file = BlankFile {
        tree: FileTree::default(),
    };
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(0_usize));
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "empty screens must leave unknown bindings Run across both passes"
    );

    let events = kit
        .events
        .lock()
        .map_or_else(|_| Vec::new(), |guard| guard.clone());
    assert!(
        events
            .iter()
            .any(|entry| entry == "enter:screen.prepare_screens")
            && events
                .iter()
                .any(|entry| entry == "leave:screen.prepare_screens")
            && events
                .iter()
                .any(|entry| entry == "enter:screen.screen.contents")
            && events
                .iter()
                .any(|entry| entry == "leave:screen.screen.contents")
            && events
                .iter()
                .any(|entry| entry == "enter:screen.screen.checks")
            && events
                .iter()
                .any(|entry| entry == "leave:screen.screen.checks"),
        "ScreenService must enter and leave prepare_screens, screen.contents, and screen.checks points"
    );
    let outcomes = kit
        .outcomes
        .lock()
        .map_or_else(|_| Vec::new(), |guard| guard.clone());
    assert!(
        outcomes
            .iter()
            .any(|entry| entry == "screen.screen.contents:run")
            && outcomes
                .iter()
                .any(|entry| entry == "screen.screen.checks:run"),
        "ClausesService and WitnessRunService must emit per-binding outcomes"
    );
}

#[test]
fn empty_screens_direct_helpers_leave_bindings_run() {
    let file = BlankFile {
        tree: FileTree::default(),
    };
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(0_usize));
    let mut verdicts = [Verdict::Run];
    Screens::empty().contents(&[binding], &file, &mut scratch, &mut verdicts);
    Screens::empty().checks(&[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "Screens::empty direct pass helpers must leave bindings Run"
    );
}

#[test]
fn checks_emits_deferred_empty_and_records_outcome_on_late_reads() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let binding = BindingNumber(Count::from(4_usize));
    let mut program = WitnessProgram::empty();
    let root = RootIndex(program.roots.len());
    program.roots.push(NEED_EMPTY);
    let _old = program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: vec![root].into_boxed_slice(),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Present,
        },
    );
    let screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = BlankFile {
        tree: FileTree::default(),
    };
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::DeferredEmpty],
        "empty witness on a binding with late reads must produce DeferredEmpty"
    );
    let outcomes = kit
        .outcomes
        .lock()
        .map_or_else(|_| Vec::new(), |guard| guard.clone());
    assert!(
        outcomes
            .iter()
            .any(|entry| entry == "screen.screen.checks:deferred_empty"),
        "WitnessRunService must emit screen.screen.checks:deferred_empty outcome"
    );
}

#[test]
fn consecutive_prepare_screens_calls_assign_distinct_instance_scope_tags() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let mut load_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = load_dict.reserve(TextBytes::from(b"".as_slice()));
    let mut logical = ryo_operators::prepare::service::logical_program();
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    ryo_operators::prepare::service::input(
        &mut logical,
        ryo_operators::PlanInput::Relation(RelationInput::from(0_u32)),
        shape,
    );
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let node = ryo_operators::prepare::service::node(
        &mut logical,
        ryo_operators::LogicalNode {
            scope: StepScope::PerFile,
            call: &call,
            inputs: ryo_operators::PlanInputList(&[]),
        },
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let prepared = prepare
        .prepare(&logical, &[], &mut load_dict)
        .expect("prepare minimal base node");
    let frozen = ryo_symbols::intern::service::freeze(load_dict);
    let programs = ryo_programs::programs(frozen, absent, Vec::new(), Vec::<LoadEntry>::new());
    let bound = ryo_programs::bound_programs(
        prepared,
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(Relation::FilesystemFile)],
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding: BindingNumber(Count::from(0_usize)),
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node,
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    let mut dict_a = ryo_symbols::intern::service::layer(ryo_programs::symbols(&programs));
    let mut dict_b = ryo_symbols::intern::service::layer(ryo_programs::symbols(&programs));
    let reqs = ScreenRequirements::for_programs(&programs);
    let s_a = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_a,
    );
    let s_b = service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_b,
    );
    assert_ne!(
        s_a.program.scope_tag, s_b.program.scope_tag,
        "consecutive prepare_screens calls on one ScreenService must assign distinct scope tags"
    );

    let other_service = make_service(&kit);
    let mut dict_c = ryo_symbols::intern::service::layer(ryo_programs::symbols(&programs));
    let s_c = other_service.prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_c,
    );
    assert_ne!(
        s_a.program.scope_tag, s_c.program.scope_tag,
        "two distinct ScreenService instances must assign distinct salted scope tags"
    );
    assert_ne!(
        s_b.program.scope_tag, s_c.program.scope_tag,
        "salted scope tags across ScreenService instances must not collide"
    );
}

#[test]
fn recovered_parse_with_declared_or_hosted_reads_never_commits_skip() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let binding = BindingNumber(Count::from(7_usize));
    let mut clauses = ClauseTable::default();
    let _old = clauses.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([]),
            early_retire: EarlyRetireEligibility::Deferred,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Present,
        },
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = RecoveredBlankFile {
        tree: FileTree::default(),
    };
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(verdicts, [Verdict::DeferredEmpty]);
}

struct RecoveredBlankFile {
    tree: FileTree,
}

impl ScreenFile for RecoveredBlankFile {
    type Tree = FileTree;
    type Reader<'r> = BlankReader;

    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(b"demo".as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/recovered.ext")
    }
    fn parse(&self) -> ParseRecovery {
        ParseRecovery::Recovered
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::NotProjected
    }
    fn complete(&self) -> Completeness {
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        }
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
    }
    fn rows_known(&self, _: Relation) -> RowsKnown {
        RowsKnown::NoRows
    }
    fn facts(&self, _: Relation) -> Facts<Self::Reader<'_>> {
        Facts::Rows(BlankReader)
    }
    fn any_word(
        &self,
        _: Relation,
        _: ColumnNumber,
        _: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        _: TextId,
        _: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        WordMatch::Misses
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, _: TextBytes<'_>) -> TextLookup {
        TextLookup::Missing
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

// --- Screen-on vs screen-off parity tests ---

struct ParityLowerEnv;
impl LowerEnv for ParityLowerEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = ryo_plan::ExpansionService<CatalogService, OperatorCatalogService<Off>, Off>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

fn lower_service(instruments: Off) -> LowerService<ParityLowerEnv> {
    LowerService::new(LowerParts {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(Off),
        expand: ryo_plan::ExpansionService::new(
            CatalogService,
            OperatorCatalogService::new(Off),
            instruments,
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(Off),
            instruments,
        ),
        typing: ryo_plan::TypingService::new(
            CatalogService,
            DescriptionService,
            TermsService,
            instruments,
        ),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments,
    })
}

fn intern_kind_words(dict: &mut Dictionary, kind_names: &[&str]) -> Cow<'static, [CellWord]> {
    Cow::Owned(
        kind_names
            .iter()
            .map(|name| {
                CellWord::from(u64::from(u32::from(
                    dict.intern(TextBytes::from(name.as_bytes())),
                )))
            })
            .collect(),
    )
}

struct ParityEnv;
impl ScreenEnv for ParityEnv {
    type Price = PriceService<Off>;
    type Clauses = ClausesService<Off>;
    type WitnessRun = WitnessRunService<Off>;
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
}

const KINDS: [&str; 4] = ["blank", "root", "function", "call"];

struct ParityIdentifiers;
impl IdentifierTest for ParityIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (word, slot) in texts.iter().zip(out.iter_mut()) {
            let text: &str = (*word).into();
            *slot = if !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}
static PARITY_IDENTIFIERS: ParityIdentifiers = ParityIdentifiers;

fn col(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}

fn new_screen_service() -> ScreenService<ParityEnv> {
    ScreenService::<ParityEnv>::new(ScreenParts {
        price: PriceService::new(Off),
        clauses: ClausesService::new(Off),
        witness_run: WitnessRunService::new(Off),
        compare: CompareService::new(Off),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        instruments: Off,
    })
}

fn local_rule(ordinal: u32, steps: Vec<OperatorCall>, emit_step: usize) -> PlannedRule {
    let scopes = vec![StepScope::PerFile; steps.len()];
    PlannedRule {
        rule: RuleOrdinal::from(ordinal),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(emit_step),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![col("span")],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

fn col_fn(function: Function, name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(name),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned()))),
        ],
    })
}

fn col_eq(name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: col(name),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            LiteralText::from(lit.to_owned()),
        ))),
    })
}

fn sel(from: usize, columns: SelectedColumns, condition: RowCondition) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(from),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

fn bind_merged_entries(
    plan: &Plan,
    merged: &ryo_operators::PreparedProgram,
    step_nodes: &ryo_plan::StepNodes,
) -> Vec<BindEntry> {
    let mut bind_entries = Vec::new();
    for (idx, rule) in plan.rules.iter().enumerate() {
        let binding = BindingNumber(Count::from(idx));
        let RuleEmit::Written(emit_info) = &rule.emit else {
            continue;
        };
        let emit_node = ryo_plan::lower::service::node(step_nodes, binding, emit_info.step);
        let out_shape = ryo_operators::prepare::service::shape(merged, emit_node);
        let subject = ryo_table::table::service::column_number(out_shape, NameText::from("file"))
            .unwrap_or(ColumnNumber::from(0_u32));
        let span_col = ryo_table::table::service::column_number(out_shape, NameText::from("span"))
            .unwrap_or(ColumnNumber::from(1_u32));
        bind_entries.push(BindEntry {
            rule: rule.rule,
            binding,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: emit_node,
                    subject,
                    key: vec![span_col].into_boxed_slice(),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([]),
                    declared: Box::new([]),
                    tree: vec![TreeNeed::Words].into_boxed_slice(),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        });
    }
    bind_entries
}

fn build_and_bind(
    rules: Vec<PlannedRule>,
) -> (
    Programs,
    BoundPrograms,
    Dictionary,
    Cow<'static, [CellWord]>,
) {
    let lower = lower_service(Off);
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let shape = Shape::from(
        CatalogService
            .columns(Relation::SyntaxTree)
            .iter()
            .map(|&column| ShapeColumn {
                name: col(<&str>::from(CatalogService.column_name(column))),
                kind: CatalogService.kind(column),
            })
            .collect::<Vec<_>>(),
    );
    let indices: HashMap<RuleOrdinal, Count> = rules
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.rule, Count::from(idx)))
        .collect();
    let plan = Plan {
        relations: vec![PlanRelation {
            name: ryo_relations::RelationName::from("syntax-tree".to_owned()),
            source: RelationSource::Catalog(Relation::SyntaxTree),
            shape,
        }],
        rules,
        unplanned: Vec::new(),
        indices,
    };
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(b"".as_slice()));
    let load_kinds = intern_kind_words(&mut dict, &KINDS);
    let (mut entries, mut worker_rules) = (Vec::new(), Vec::new());
    for (idx, rule) in plan.rules.iter().enumerate() {
        let wr = WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(idx)),
            slice: BindingSlice::Ordinary,
        };
        let prepared = lower.logical(&plan, core::slice::from_ref(&wr), |logical, _| {
            prepare
                .prepare(logical, &load_kinds, &mut dict)
                .expect("prepare rule")
        });
        entries.push(LoadEntry {
            rule: rule.rule,
            result: Ok(AdmittedRule {
                plan: prepared,
                bases: Box::new([]),
                hosted: Box::new([]),
                admission: Admission {
                    file_cells: HostFiles::Unkeyed,
                    sliced_host: HostSlicing::Unsliced,
                    file_inventory: InventoryNeed::Unneeded,
                    layout: LayoutUse::Unproved,
                },
                coverage: Vec::new(),
            }),
        });
        worker_rules.push(wr);
    }
    let frozen = ryo_symbols::intern::service::freeze(dict);
    let mut owner_dict = ryo_symbols::intern::service::layer(&frozen);
    let kind_words = intern_kind_words(&mut owner_dict, &KINDS);
    let (merged, step_nodes) = lower.logical(&plan, &worker_rules, |logical, nodes| {
        let prepared = prepare
            .prepare(logical, &kind_words, &mut owner_dict)
            .expect("prepare merged");
        (prepared, nodes)
    });
    let bind_entries = bind_merged_entries(&plan, &merged, &step_nodes);
    let programs = ryo_programs::programs(frozen, absent, vec![plan], entries);
    let bound = ryo_programs::bound_programs(
        merged,
        step_nodes,
        vec![InputSource::Filled(Relation::SyntaxTree)],
        bind_entries,
    );
    (programs, bound, owner_dict, kind_words)
}

fn prepare_claimed_screens(
    service: &ScreenService<ParityEnv>,
    programs: &Programs,
    bound: &BoundPrograms,
    admitted: &[RuleOrdinal],
    owner_dict: &mut Dictionary,
) -> Screens {
    let kind_names: Vec<NameText<'static>> =
        KINDS.iter().map(|&kind| NameText::from(kind)).collect();
    let offers = [RelationOffer {
        relation: Relation::SyntaxTree,
        offered: Offered {
            numbered: Numbering::Numbered,
            expands: Expansions::Excluded,
            available: Availability::Available,
            absent: Presence::Absent,
        },
    }];
    let lang = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &kind_names,
        fields: &[],
        words: SourceWords::Declared {
            identifier: &PARITY_IDENTIFIERS,
            columns: &[],
        },
        relations: &offers,
    };
    let reqs = ScreenRequirements::for_programs(programs);
    service.prepare_screens(
        programs,
        &reqs,
        bound,
        admitted,
        ScreenTarget::Claimed(&lang),
        owner_dict,
    )
}

#[derive(Clone, Copy)]
struct NoReader;
#[derive(Clone, Copy)]
struct NoCursor;
impl ColumnRead for NoCursor {
    fn at(&self, _: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}
impl StoredRead for NoReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl TableColumns for NoReader {
    type Cursor<'c> = NoCursor;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        NoCursor
    }
}

struct ParityFile {
    tree: FileTree,
    source: Vec<u8>,
    words: Vec<TextId>,
    dict: Dictionary,
    complete: Completeness,
    parse: ParseRecovery,
    unknown_facts: bool,
}

impl ParityFile {
    fn new(programs: &Programs, source: &[u8], tokens: &[(u16, u32, u32)]) -> Self {
        let mut dict = ryo_symbols::intern::service::layer(ryo_programs::symbols(programs));
        let mut tree = FileTree::default();
        {
            let mut w =
                ryo_tree::tree_write::service::writer(&mut tree, Count::from(tokens.len() + 1));
            w.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
            for &(kind, start, end) in tokens {
                w.token(
                    KindBits::from(kind),
                    NO_FIELD,
                    Offset::from(start),
                    Offset::from(end),
                );
            }
            w.leave_node(Offset::from(u32::try_from(source.len()).unwrap_or(0_u32)));
            let _finished = ryo_tree::tree_write::service::finished(&mut w);
        }
        let mut words = vec![dict.intern(TextBytes::from(b"".as_slice()))];
        for &(_, start, end) in tokens {
            let slice = source
                .get(usize::try_from(start).unwrap_or(0)..usize::try_from(end).unwrap_or(0))
                .unwrap_or_default();
            words.push(dict.intern(TextBytes::from(slice)));
        }
        Self {
            tree,
            source: source.to_vec(),
            words,
            dict,
            complete: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            parse: ParseRecovery::Whole,
            unknown_facts: false,
        }
    }
}

impl ScreenFile for ParityFile {
    type Tree = FileTree;
    type Reader<'r> = NoReader;
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(self.source.as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/parity.ext")
    }
    fn parse(&self) -> ParseRecovery {
        self.parse
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::Projected(&self.words)
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
    }
    fn rows_known(&self, _: Relation) -> RowsKnown {
        if self.unknown_facts {
            RowsKnown::Unknown
        } else {
            RowsKnown::NoRows
        }
    }
    fn facts(&self, _: Relation) -> Facts<Self::Reader<'_>> {
        if self.unknown_facts {
            Facts::Unknown
        } else {
            Facts::Rows(NoReader)
        }
    }
    fn any_word(
        &self,
        _: Relation,
        _: ColumnNumber,
        _: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        WordScan::Unknown
    }
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        test(self.dict.text(word))
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.dict.find(spelling)
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

struct EvalInputs<'a> {
    tree: &'a FileTree,
    kind_words: &'a [CellWord],
    text_kinds: Vec<TextCarriage>,
}
impl PlanInputs<Store> for EvalInputs<'_> {
    type Tree = FileTree;
    fn facts(&self, _: RelationInput) -> FactRows<TestTable> {
        FactRows::Refused(OperatorFault::NotRun)
    }
    fn fill(
        &mut self,
        _: RelationInput,
        _: &Demand,
        _: &mut FileBuffers<Store>,
        _: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn frontier(&self, _: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn hosted(&self, _: HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn supplied(&self, _: InputNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn observation(&self, _: BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn tree(&self) -> &Self::Tree {
        self.tree
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(1_u64))
    }
    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }
    fn native_extent(&self, _: RelationInput) -> NativeExtent {
        NativeExtent::Own
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        &self.text_kinds
    }
}

struct NoRender;
impl RenderRows for NoRender {
    fn render<'a>(
        &mut self,
        _: impl Iterator<Item = RenderRequest<'a>>,
        _: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

struct EvalResources<'a> {
    source: &'a [u8],
    absent: TextId,
    dict: Dictionary,
}
impl Resources for EvalResources<'_> {
    type Render<'a>
        = NoRender
    where
        Self: 'a;
    fn path(&self, _: CellWord) -> TextBytes<'_> {
        TextBytes::from(b"src/parity.ext".as_slice())
    }
    fn capture_path(&self, _: CellWord) -> Result<CapturePath, OperatorFault> {
        Err(OperatorFault::NotRun)
    }
    fn absent_word(&self) -> TextId {
        self.absent
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        NoRender
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(self.source)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dict
    }
}

fn eval_spans_screen_off(
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile,
    kind_words: &[CellWord],
) -> BTreeSet<(u32, u32)> {
    let plan = ryo_programs::bound_plan(bound);
    let emit = ryo_programs::bound_emit(bound, binding);
    let runner = RunService::new(
        KernelsService::new(CompareService::new(Off), Off),
        StopsService::new(Off),
        Off,
    );
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut inputs = EvalInputs {
        tree: &file.tree,
        kind_words,
        text_kinds: vec![TextCarriage::Carries; KINDS.len()],
    };
    let mut resources = EvalResources {
        source: &file.source,
        absent: ryo_programs::absent_word(programs),
        dict: ryo_symbols::intern::service::layer(ryo_programs::symbols(programs)),
    };
    runner
        .run(plan, emit.node, &mut buffers, &mut inputs, &mut resources)
        .expect("evaluate rule");
    let NodeRows::Materialized(reader) = ryo_operators::run::service::rows(&buffers, emit.node)
    else {
        return BTreeSet::new();
    };
    let span_col = emit.key.first().copied().expect("span key column");
    let mut spans = BTreeSet::new();
    for row in 0_usize..usize::from(reader.rows()) {
        let word = reader.cell(RowNumber::from(u32::try_from(row).unwrap_or(0)), span_col);
        if let Value::Span(span) = CellsService.decode(CellKind::Span, word) {
            let _ins = spans.insert((u32::from(span.start), u32::from(span.end)));
        }
    }
    spans
}

fn eval_spans_screen_on(
    service: &ScreenService<ParityEnv>,
    screens: &Screens,
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile,
    kind_words: &[CellWord],
) -> (Verdict, BTreeSet<(u32, u32)>) {
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(screens, &[binding], file, &mut scratch, &mut verdicts);
    service.checks(screens, &[binding], file, &mut scratch, &mut verdicts);
    let spans = match verdicts[0] {
        Verdict::Skip | Verdict::DeferredEmpty => BTreeSet::new(),
        Verdict::ExactCandidate => {
            let mut set = BTreeSet::new();
            for loc in scratch.located(screens, binding) {
                for pos in loc.nodes.iter() {
                    let span = file.tree.span_of(pos);
                    let _ins = set.insert((u32::from(span.start), u32::from(span.end)));
                }
            }
            set
        }
        Verdict::Run | Verdict::Absent => {
            eval_spans_screen_off(programs, bound, binding, file, kind_words)
        }
    };
    (verdicts[0], spans)
}

fn derived_lower_rule() -> PlannedRule {
    local_rule(
        2,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::Items(
                    vec![
                        ryo_operators::SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("file"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("file"),
                        },
                        ryo_operators::SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("span"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("span"),
                        },
                        ryo_operators::SelectItem {
                            value: PlanExpression::Call(FunctionCall {
                                function: Function::Lower,
                                arguments: vec![PlanExpression::Column(ExpressionColumn {
                                    column: col("text"),
                                    alias: SourceAlias::Unwritten,
                                })],
                            }),
                            name: col("ltext"),
                        },
                    ]
                    .into(),
                ),
                RowCondition::Every,
            ),
            sel(
                1,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::GlobAny, "ltext", "foo").into()),
            ),
        ],
        2,
    )
}

fn build_parity_suite() -> (
    ScreenService<ParityEnv>,
    Programs,
    BoundPrograms,
    Screens,
    Cow<'static, [CellWord]>,
) {
    let r_antijoin = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::GlobAny, "text", "excluded_kw").into()),
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(0),
                right: StepNumber::from(1),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
            OperatorCall::Project(ProjectArguments {
                from: StepNumber::from(2),
                columns: vec![col("file"), col("span")],
            }),
        ],
        3,
    );
    let r_starts_with = local_rule(
        1,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::StartsWith, "text", "get").into()),
            ),
        ],
        1,
    );
    let r_derived_lower = derived_lower_rule();
    let r_unrepresented = local_rule(
        3,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                SelectedColumns::All,
                RowCondition::Tested(
                    PlanExpression::And(ExpressionPair {
                        left: Box::new(col_eq("kind", "function")),
                        right: Box::new(col_fn(Function::GlobAny, "text", "target_fn")),
                    })
                    .into(),
                ),
            ),
            OperatorCall::Project(ProjectArguments {
                from: StepNumber::from(1),
                columns: vec![col("file"), col("span"), col("id")],
            }),
        ],
        2,
    );
    let (programs, bound, mut owner_dict, kind_words) = build_and_bind(vec![
        r_antijoin,
        r_starts_with,
        r_derived_lower,
        r_unrepresented,
    ]);
    let service = new_screen_service();
    let screens = prepare_claimed_screens(
        &service,
        &programs,
        &bound,
        &[
            RuleOrdinal::from(0_u32),
            RuleOrdinal::from(1_u32),
            RuleOrdinal::from(2_u32),
            RuleOrdinal::from(3_u32),
        ],
        &mut owner_dict,
    );
    (service, programs, bound, screens, kind_words)
}

#[test]
fn the_screen_never_changes_a_finding() {
    let (service, programs, bound, screens, kind_words) = build_parity_suite();
    let file_normal = ParityFile::new(
        &programs,
        b"getUser FOO target_fn",
        &[(2_u16, 0, 7), (2_u16, 8, 11), (3_u16, 12, 21)],
    );
    let mut file_partial =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_partial.complete.words = ProjectionCoverage::Partial;
    file_partial.complete.kinds = ProjectionCoverage::Partial;
    let mut file_unknown =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_unknown.unknown_facts = true;
    let mut file_recovered =
        ParityFile::new(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_recovered.parse = ParseRecovery::Recovered;

    for file in [&file_normal, &file_partial, &file_unknown, &file_recovered] {
        for idx in 0_usize..4_usize {
            let binding = BindingNumber(Count::from(idx));
            let expected = eval_spans_screen_off(&programs, &bound, binding, file, &kind_words);
            let (verdict, actual) = eval_spans_screen_on(
                &service,
                &screens,
                &programs,
                &bound,
                binding,
                file,
                &kind_words,
            );
            assert_eq!(
                actual, expected,
                "screen-on ({verdict:?}) must equal screen-off for binding {idx}"
            );
        }
    }
    let (v3, spans3) = eval_spans_screen_on(
        &service,
        &screens,
        &programs,
        &bound,
        BindingNumber(Count::from(3_usize)),
        &file_normal,
        &kind_words,
    );
    assert_eq!(
        v3,
        Verdict::Skip,
        "Kind + Text witness intersection proves call-only target_fn empty"
    );
    assert!(
        spans3.is_empty(),
        "call node with target_fn text must produce 0 findings"
    );
    let file_matching_kind = ParityFile::new(&programs, b"target_fn", &[(2_u16, 0, 9)]);
    let (v3_match, spans3_match) = eval_spans_screen_on(
        &service,
        &screens,
        &programs,
        &bound,
        BindingNumber(Count::from(3_usize)),
        &file_matching_kind,
        &kind_words,
    );
    assert_ne!(
        v3_match,
        Verdict::Skip,
        "matching function node with target_fn must never be skipped"
    );
    assert_eq!(spans3_match.len(), 1_usize);
}

#[test]
fn answered_rows_equal_evaluated_rows() {
    let (service, programs, bound, screens, kind_words) = build_parity_suite();
    let files = [
        ParityFile::new(&programs, b"keep_fn", &[(2_u16, 0, 7)]),
        ParityFile::new(&programs, b"getUser", &[(2_u16, 0, 7)]),
        ParityFile::new(&programs, b"FOO", &[(2_u16, 0, 3)]),
        ParityFile::new(&programs, b"target_fn", &[(2_u16, 0, 9)]),
        ParityFile::new(&programs, b"target_fn", &[(3_u16, 0, 9)]),
    ];
    for file in &files {
        for idx in 0_usize..4_usize {
            let binding = BindingNumber(Count::from(idx));
            let evaluated = eval_spans_screen_off(&programs, &bound, binding, file, &kind_words);
            let (_, answered) = eval_spans_screen_on(
                &service,
                &screens,
                &programs,
                &bound,
                binding,
                file,
                &kind_words,
            );
            assert_eq!(
                answered, evaluated,
                "answered rows must equal evaluated rows for binding {idx}"
            );
        }
    }
}

#[test]
fn text_literal_witness_activates_literal_positions_index() {
    let (service, programs, _bound, screens, _kind_words) = build_parity_suite();
    let file = ParityFile::new(&programs, b"target_fn", &[(2_u16, 0, 9)]);
    let binding = BindingNumber(Count::from(3_usize));
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(verdicts[0], Verdict::Run);
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert!(
        usize::from(scratch.literal_positions()) > 0_usize,
        "exact literal text witness must index positions via LiteralPositions"
    );
}
