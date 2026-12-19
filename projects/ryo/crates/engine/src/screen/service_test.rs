//! Tests for `ScreenService`, shared preparation, two-pass screening, and outcome recording.
use super::concepts::clauses::interface::ClausesServicePort;
use super::concepts::clauses::types::{
    BindingClausePlan, ClauseTable, CutStatus, EarlyRetireEligibility, UnsatisfiableFlag,
};
use super::concepts::compile::types::{
    BindingWitnessPlan, RootIndex, ScreenDomain, WitnessProgram,
};
use super::concepts::witness_run::interface::WitnessRunServicePort;
use super::interface::{
    ScreenFileServicePort, ScreenPreparationServicePort as _, ScreenServicePort,
};
use super::types::{
    Availability, Completeness, DomainDemand, Facts, Numbering, Offered, ParseRecovery,
    PositionWords, ProjectionCoverage, RelationOffer, RowsKnown, ScreenLanguage,
    ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens, Verdict,
};
use crate::scan::service_test as wiring;
use crate::scan::service_test::fake_store::{Store, TestTable};
use crate::screen::types::ScreenDemand;
use core::iter::Empty;
use ryo_plan::lower::types::LogicalInputs;

use crate::screen::concepts::clauses::interface::ClausesSessionServicePort as _;
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::constants::NEED_EMPTY;
use crate::screen::concepts::compile::types::{
    DomainId, ExactProjectionSpec, ExactRowState, FactSlot, NeedId, RootCertificate, ScreenNeed,
    SyntaxOnlyFlag, TargetOffer,
};
use crate::screen::concepts::exact::interface::{
    BindingRequirementsServicePort, ColumnAnalysisServicePort, ExactRowsServicePort,
    ExactServicePort, ProjectExactServicePort, RelationFactsServicePort, SourceMetadataServicePort,
};
use crate::screen::concepts::exact::types::{
    ColumnProvenance, DomainColumnAlignment, FactKeyColumn, Proof, SourceColumnInfo,
};
use crate::screen::concepts::witness_run::interface::WitnessRunSessionServicePort as _;
use crate::screen::concepts::word_patterns::types::PatternText;
use crate::screen::interface::ScreenSessionServicePort as _;
use crate::screen::types::ScreenPlan;
use crate::screen::types::ScreenResults;
use crate::screen::types::ScreenText;
use crate::screen::types::{CertifiedNodesIter, LocatedNodesIter};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::WithheldInput;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::interface::RunServicePort as _;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeRows;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, Plan, PlannedRule, StepNodes, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BindLanguage;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundEmitView;
use ryo_programs::bind::types::BoundParts;
use ryo_programs::bind::types::BoundPlanView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::InputSource;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::bind::types::TreeNeed;
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{
    Expansions, FactForm, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::Value;
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;

use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, DirectSlice, NameText, Offset, RowCount, RowNumber,
    ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{
    Element, FieldCode, FileColumns, KindBits, KindsPresent, Presence,
};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(test)]
mod preparation;

/// Recording `Instruments` double checking balanced enter/leave pairs and outcomes.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecordingKit {
    /// Tag the exact analyzer's events in the shared recorder to prove its injection.
    source: &'static str,
    events: Arc<Mutex<Vec<String>>>,
    outcomes: Arc<Mutex<Vec<String>>>,
}

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let name: &'static str = point.into();
        if let Ok(mut log) = self.events.lock() {
            log.push(format!("{}enter:{name}", self.source));
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let name: &'static str = start.into();
        if let Ok(mut log) = self.events.lock() {
            log.push(format!("{}leave:{name}", self.source));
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

#[derive(Clone, Copy)]
struct BlankReader;
#[derive(Clone, Copy)]
struct BlankCursor;
impl ColumnRead for BlankCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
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

struct BlankFile<T> {
    tree: T,
}

impl<T: TreeReadServicePort> ScreenFileServicePort for BlankFile<T> {
    type Reader<'r> = BlankReader;

    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.tree.intersects(kinds)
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
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::Rows(core::iter::empty())
    }
    fn word_text(&self, _word: TextId) -> ScreenText<'_> {
        ScreenText::Direct(b"".as_slice())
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

fn make_service(kit: &RecordingKit) -> impl ScreenServicePort {
    super::factory::new(
        super::concepts::cost::factory::new(
            super::concepts::compact::factory::new(kit.clone()),
            Count::from,
            kit.clone(),
        ),
        super::concepts::clause_binding::factory::new(
            wiring::dictionaries(kit.clone()),
            kit.clone(),
        ),
        super::concepts::clauses::factory::new(kit.clone()),
        super::concepts::witness_run::factory::new(
            super::concepts::probe::factory::new(kit.clone()),
            super::concepts::fact_words::factory::new(
                super::concepts::word_patterns::factory::new(wiring::compare(Off), kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        ),
        super::concepts::compile::factory::new(
            super::concepts::word_patterns::factory::new(wiring::compare(Off), kit.clone()),
            crate::screen::concepts::exact::factory::new(
                crate::scan::service_test::relations(Off),
                crate::scan::service_test::test_catalog(),
                RecordingKit {
                    source: "exact:",
                    ..kit.clone()
                },
            ),
            ryo_relations::description::factory::new(kit.clone()),
            kit.clone(),
        ),
        super::concepts::roots::factory::new(kit.clone()),
        kit.clone(),
    )
}

#[test]
fn prepare_empty_admissions_returns_empty_screens_and_balances_points() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let load_dict_service = wiring::dictionaries(Off);
    let mut load_dict = load_dict_service.layer(&FrozenDictionary::default());
    let absent = load_dict_service.reserve(&mut load_dict, TextBytes::from(b"".as_slice()));
    let frozen = load_dict_service.freeze(load_dict);
    let mut owner_dict = wiring::dictionaries(Off).layer(&frozen);
    let programs = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: Vec::new(),
        bindings: Vec::<BindEntry>::new(),
    });
    let reqs = ScreenRequirements::for_programs(&programs);
    let screens = with_preparation(&service, &PARITY_IDENTIFIERS).prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[],
        ScreenTarget::Unclaimed,
        &mut owner_dict,
    );
    assert!(
        ScreenPlan::from(&screens).asked_first.is_empty(),
        "empty admission must have empty asked_first"
    );
    assert_eq!(
        ScreenPlan::from(&screens).requirement_programs,
        Count::from(0_usize),
        "empty admission must insert zero requirement programs"
    );
    assert!(
        ScreenDemand::from((&screens, BindingNumber(Count::from(0_usize))))
            .tree_needs
            .is_empty(),
        "empty screens must report empty tree_needs"
    );

    let file = BlankFile {
        tree: wiring::trees(Off).empty(),
    };
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(0_usize));
    let mut verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut scratch).contents(&screens, &[binding], &mut verdicts);
    with_screen(&service, &file, &mut scratch).checks(&screens, &[binding], &mut verdicts);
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
fn empty_screens_without_recording_leave_bindings_run() {
    let file = BlankFile {
        tree: wiring::trees(Off).empty(),
    };
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(0_usize));
    let mut verdicts = [Verdict::Run];
    let clauses = crate::screen::concepts::clauses::factory::new(Off);
    with_clauses(&clauses, &file, &mut scratch).contents(
        &Screens::empty(),
        &[binding],
        &mut verdicts,
    );
    let witnesses = crate::screen::concepts::witness_run::factory::new(
        crate::screen::concepts::probe::factory::new(Off),
        crate::screen::concepts::fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    with_witness_run(&witnesses, &file, &mut scratch).checks(
        &Screens::empty(),
        &[binding],
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "Empty screen passes must leave bindings Run"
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
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = BlankFile {
        tree: wiring::trees(Off).empty(),
    };
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut scratch).checks(&screens, &[binding], &mut verdicts);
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

fn assert_compilation_phases(kit: &RecordingKit) {
    let events = kit.events.lock().expect("recorded screen timings");
    let phases: Vec<_> = events
        .iter()
        .map(String::as_str)
        .filter(|event| {
            event.ends_with("screen.prepare.roots")
                || event.ends_with("screen.prepare.proof")
                || event.ends_with("screen.prepare.bind_clauses")
        })
        .collect();
    assert_eq!(
        phases,
        [
            "enter:screen.prepare.roots",
            "leave:screen.prepare.roots",
            "enter:screen.prepare.proof",
            "leave:screen.prepare.proof",
            "exact:enter:screen.prepare.bind_clauses",
            "exact:leave:screen.prepare.bind_clauses"
        ]
        .repeat(2)
    );
}

#[test]
fn consecutive_prepare_screens_calls_assign_distinct_instance_scope_tags() {
    let kit = RecordingKit::default();
    let service = make_service(&kit);
    let load_dict_service = wiring::dictionaries(Off);
    let mut load_dict = load_dict_service.layer(&FrozenDictionary::default());
    let absent = load_dict_service.reserve(&mut load_dict, TextBytes::from(b"".as_slice()));
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let relation = RelationInput::from(0_u32);
    graph.input(&mut logical, PlanInput::Relation(relation), shape);
    let call = OperatorCall::Base(relation);
    let node = graph.node(
        &mut logical,
        LogicalNode {
            scope: StepScope::PerFile,
            call: &call,
            inputs: PlanInputList(&[]),
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let prepared = prepare
        .prepare(&logical, &[], &mut load_dict)
        .expect("prepare minimal base node");
    let frozen = load_dict_service.freeze(load_dict);
    let programs = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
    let bound = BoundPrograms::from(BoundParts {
        plan: prepared,
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(Relation::FilesystemFile)],
        bindings: vec![BindEntry {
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
    });
    let mut dict_a = wiring::dictionaries(Off).layer(ProgramSymbolsView::from(&programs).0);
    let mut dict_b = wiring::dictionaries(Off).layer(ProgramSymbolsView::from(&programs).0);
    let reqs = ScreenRequirements::for_programs(&programs);
    let s_a = with_preparation(&service, &PARITY_IDENTIFIERS).prepare_screens(
        &programs,
        &reqs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        ScreenTarget::Unclaimed,
        &mut dict_a,
    );
    let s_b = with_preparation(&service, &PARITY_IDENTIFIERS).prepare_screens(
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

    assert_compilation_phases(&kit);
    let other_service = make_service(&kit);
    let mut dict_c = wiring::dictionaries(Off).layer(ProgramSymbolsView::from(&programs).0);
    let s_c = with_preparation(&other_service, &PARITY_IDENTIFIERS).prepare_screens(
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
            crossings: Box::new([]),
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
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = RecoveredBlankFile {
        tree: wiring::trees(Off).empty(),
    };
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut scratch).contents(&screens, &[binding], &mut verdicts);
    with_screen(&service, &file, &mut scratch).checks(&screens, &[binding], &mut verdicts);
    assert_eq!(verdicts, [Verdict::DeferredEmpty]);
}

struct RecoveredBlankFile<T> {
    tree: T,
}

impl<T: TreeReadServicePort> ScreenFileServicePort for RecoveredBlankFile<T> {
    type Reader<'r> = BlankReader;

    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.tree.intersects(kinds)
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
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::Rows(core::iter::empty())
    }
    fn word_text(&self, _: TextId) -> ScreenText<'_> {
        ScreenText::Direct(b"".as_slice())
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

fn intern_kind_words(dict: &mut Dictionary, kind_names: &[&str]) -> Cow<'static, [CellWord]> {
    let dictionaries = wiring::dictionaries(Off);
    Cow::Owned(
        kind_names
            .iter()
            .map(|name| {
                CellWord::from(u64::from(u32::from(
                    dictionaries.intern(dict, TextBytes::from(name.as_bytes())),
                )))
            })
            .collect(),
    )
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

fn catalog_exact() -> impl ExactServicePort + Send + Sync {
    crate::screen::concepts::exact::factory::new(
        crate::scan::service_test::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    )
}

pub(crate) fn new_screen_service() -> impl ScreenServicePort {
    with_analysis(catalog_exact())
}

fn with_analysis<A>(exact: A) -> impl ScreenServicePort
where
    A: ExactServicePort + Send + Sync,
{
    super::factory::new(
        super::concepts::cost::factory::new(
            super::concepts::compact::factory::new(Off),
            Count::from,
            Off,
        ),
        super::concepts::clause_binding::factory::new(wiring::dictionaries(Off), Off),
        super::concepts::clauses::factory::new(Off),
        super::concepts::witness_run::factory::new(
            super::concepts::probe::factory::new(Off),
            super::concepts::fact_words::factory::new(
                super::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
                Off,
            ),
            Off,
        ),
        super::concepts::compile::factory::new(
            super::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            exact,
            ryo_relations::description::factory::new(Off),
            Off,
        ),
        super::concepts::roots::factory::new(Off),
        Off,
    )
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
    merged: &PreparedProgram,
    step_nodes: &StepNodes,
) -> Vec<BindEntry> {
    let mut bind_entries = Vec::new();
    for (idx, rule) in plan.rules.iter().enumerate() {
        let binding = BindingNumber(Count::from(idx));
        let RuleEmit::Written(emit_info) = &rule.emit else {
            continue;
        };
        let emit_node = step_nodes[(binding, emit_info.step)];
        let out_shape = PreparedNode::from((merged, emit_node)).shape;
        let subject = ColumnNumber::try_from((out_shape, NameText::from("file")))
            .unwrap_or(ColumnNumber::from(0_u32));
        let span_col = ColumnNumber::try_from((out_shape, NameText::from("span")))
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
    let lower = wiring::lower_service(Off);
    let prepare = crate::scan::service_test::test_prepare();
    let shape = Shape::from(
        crate::scan::service_test::relations(Off)
            .columns(Relation::SyntaxTree)
            .iter()
            .map(|&column| ShapeColumn {
                name: col(<&str>::from(
                    crate::scan::service_test::relations(Off).column_name(column),
                )),
                kind: crate::scan::service_test::relations(Off).kind(column),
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
            name: RelationName::from("syntax-tree".to_owned()),
            source: RelationSource::Catalog(Relation::SyntaxTree),
            shape,
        }],
        rules,
        unplanned: Vec::new(),
        indices,
    };
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let load_kinds = intern_kind_words(&mut dict, &KINDS);
    let (mut entries, mut worker_rules) = (Vec::new(), Vec::new());
    for (idx, rule) in plan.rules.iter().enumerate() {
        let wr = WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(idx)),
            slice: BindingSlice::Ordinary,
        };
        let graph = lower.logical(&plan, core::slice::from_ref(&wr));
        let lists = LogicalInputs::from(&graph);
        let prepared = prepare
            .prepare(&lower.program(&lists), &load_kinds, &mut dict)
            .expect("prepare rule");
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
    let frozen = dict_service.freeze(dict);
    let mut owner_dict = wiring::dictionaries(Off).layer(&frozen);
    let kind_words = intern_kind_words(&mut owner_dict, &KINDS);
    let graph = lower.logical(&plan, &worker_rules);
    let lists = LogicalInputs::from(&graph);
    let merged = prepare
        .prepare(&lower.program(&lists), &kind_words, &mut owner_dict)
        .expect("prepare merged");
    let step_nodes = StepNodes::from(graph);
    let bind_entries = bind_merged_entries(&plan, &merged, &step_nodes);
    let programs = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: entries,
    });
    let bound = BoundPrograms::from(BoundParts {
        plan: merged,
        nodes: step_nodes,
        inputs: vec![InputSource::Filled(Relation::SyntaxTree)],
        bindings: bind_entries,
    });
    (programs, bound, owner_dict, kind_words)
}

fn prepare_claimed_screens(
    service: &impl ScreenServicePort,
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
        word_columns: &[],
        relations: &offers,
    };
    let reqs = ScreenRequirements::for_programs(programs);
    with_preparation(service, &PARITY_IDENTIFIERS).prepare_screens(
        programs,
        &reqs,
        bound,
        admitted,
        ScreenTarget::Claimed(&lang),
        owner_dict,
    )
}

fn parity_file(
    programs: &Programs,
    source: &[u8],
    tokens: &[(u16, u32, u32)],
) -> ParityFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort> {
    ParityFile::new(
        wiring::dictionaries(Off),
        wiring::trees(Off).empty(),
        programs,
        source,
        tokens,
    )
}

struct ParityFile<D, T> {
    dictionaries: D,
    tree: T,
    source: Vec<u8>,
    words: Vec<TextId>,
    dict: Dictionary,
    complete: Completeness,
    parse: ParseRecovery,
    unknown_facts: bool,
    comment_text: Option<&'static [u8]>,
    comment_partial: Presence,
}

impl<T: TreeReadServicePort, D: InternServicePort<Instruments = Off>> ParityFile<D, T> {
    fn new(
        dict_service: D,
        mut tree: T,
        programs: &Programs,
        source: &[u8],
        tokens: &[(u16, u32, u32)],
    ) -> Self {
        let mut dict = dict_service.layer(ProgramSymbolsView::from(programs).0);

        {
            let w = tree.writer(Count::from(tokens.len() + 1));
            w.enter_node(
                KindBits::from(1_u16),
                FieldCode::NO_FIELD,
                Offset::from(0_u32),
            );
            for &(kind, start, end) in tokens {
                w.token(
                    KindBits::from(kind),
                    FieldCode::NO_FIELD,
                    Offset::from(start),
                    Offset::from(end),
                );
            }
            w.leave_node(Offset::from(u32::try_from(source.len()).unwrap_or(0_u32)));
            let _finished = w.finished();
        }
        let mut words = vec![dict_service.intern(&mut dict, TextBytes::from(b"".as_slice()))];
        for &(_, start, end) in tokens {
            let slice = source
                .get(usize::try_from(start).unwrap_or(0)..usize::try_from(end).unwrap_or(0))
                .unwrap_or_default();
            words.push(dict_service.intern(&mut dict, TextBytes::from(slice)));
        }
        Self {
            tree,
            source: source.to_vec(),
            words,
            dict,
            dictionaries: dict_service,
            complete: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            parse: ParseRecovery::Whole,
            unknown_facts: false,
            comment_text: None,
            comment_partial: Presence::Absent,
        }
    }
}

impl<T: TreeReadServicePort, D: InternServicePort<Instruments = Off>> ScreenFileServicePort
    for ParityFile<D, T>
{
    type Reader<'r> = GuardReader;
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.tree.intersects(kinds)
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
        if self.comment_partial == Presence::Present {
            Cow::Owned(vec![Relation::Comment])
        } else {
            Cow::Borrowed(&[])
        }
    }
    fn rows_known(&self, relation: Relation) -> RowsKnown {
        if self.unknown_facts {
            RowsKnown::Unknown
        } else if relation == Relation::Comment {
            if self.comment_partial == Presence::Present {
                RowsKnown::Unknown
            } else if self.comment_text.is_some() {
                RowsKnown::Rows
            } else {
                RowsKnown::NoRows
            }
        } else {
            RowsKnown::NoRows
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        if self.unknown_facts {
            Facts::Unknown
        } else if relation == Relation::Comment {
            if self.comment_partial == Presence::Present {
                return Facts::Unknown;
            }
            if let Some(spelling) = self.comment_text {
                let id = match self
                    .dictionaries
                    .find(&self.dict, TextBytes::from(spelling))
                {
                    TextLookup::Found(found) => found,
                    TextLookup::Missing => TextId::from(0_u32),
                };
                return Facts::Rows(GuardReader::One(OneCommentReader {
                    text_word: CellWord::from(u64::from(u32::from(id))),
                }));
            }
            Facts::Rows(GuardReader::Empty)
        } else {
            Facts::Rows(GuardReader::Empty)
        }
    }
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::<Empty<ScreenWord<'_>>>::Unknown
    }
    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        ScreenText::Direct(<&[u8]>::from(self.dictionaries.text(&self.dict, word)))
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dict, spelling)
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

struct EvalInputs<'a, T> {
    tree: &'a T,
    kind_words: &'a [CellWord],
    text_kinds: Vec<TextCarriage>,
}
impl<T: TreeReadServicePort> PlanInputs<Store> for EvalInputs<'_, T> {
    type TreeReader = T::Lookup;
    fn facts(&self, _: RelationInput) -> FactRows<TestTable> {
        FactRows::Refused(OperatorFault::NotRun)
    }
    type Fill<'a, W>
        = NoFill
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = Store> + 'a;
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
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.tree.lookup()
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
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(|_| Err(OperatorFault::NotRun))
    }
}

struct EvalResources<'a, D> {
    dictionaries: D,
    source: &'a [u8],
    absent: TextId,
    dict: Dictionary,
}
impl<D: InternServicePort<Instruments = Off>> Resources for EvalResources<'_, D> {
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
    fn words(&self) -> &Dictionary {
        &self.dict
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dict, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.dict, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dict
    }
}

fn eval_spans_screen_off(
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort>,
    kind_words: &[CellWord],
) -> BTreeSet<(u32, u32)> {
    let plan = BoundPlanView::from(bound).0;
    let emit = BoundEmitView::from((bound, binding))
        .0
        .expect("binding has emit");
    let factory = Store::default();
    let mut runner =
        crate::scan::service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut inputs = EvalInputs {
        tree: &file.tree,
        kind_words,
        text_kinds: vec![
            TextCarriage::Omitted,
            TextCarriage::Omitted,
            TextCarriage::Carries,
            TextCarriage::Carries,
        ],
    };
    let mut resources = EvalResources {
        dictionaries: file.dictionaries.clone(),
        source: &file.source,
        absent: ProgramAbsentWordView::from(programs).0,
        dict: wiring::dictionaries(Off).layer(ProgramSymbolsView::from(programs).0),
    };
    runner.file()(&mut inputs, &mut resources)
        .run(plan, emit.node)
        .expect("evaluate rule");
    let NodeRows::Materialized(reader) = runner.rows(emit.node) else {
        return BTreeSet::new();
    };
    let span_col = emit.key.first().copied().expect("span key column");
    let mut spans = BTreeSet::new();
    for row in 0_usize..usize::from(reader.rows()) {
        let word = reader.cell(RowNumber::from(u32::try_from(row).unwrap_or(0)), span_col);
        if let Value::Span(span) =
            ryo_relations::cells::factory::new(Off).decode(CellKind::Span, word)
        {
            let _ins = spans.insert((u32::from(span.start), u32::from(span.end)));
        }
    }
    spans
}

fn eval_spans_screen_on(
    service: &impl ScreenServicePort,
    screens: &Screens,
    programs: &Programs,
    bound: &BoundPrograms,
    binding: BindingNumber,
    file: &ParityFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort>,
    kind_words: &[CellWord],
) -> (Verdict, BTreeSet<(u32, u32)>) {
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    with_screen(service, file, &mut scratch).contents(screens, &[binding], &mut verdicts);
    with_screen(service, file, &mut scratch).checks(screens, &[binding], &mut verdicts);
    let spans = match verdicts[0] {
        Verdict::Skip | Verdict::DeferredEmpty => BTreeSet::new(),
        Verdict::ExactCandidate => {
            let mut set = BTreeSet::new();
            for loc in CertifiedNodesIter::from((&scratch, screens, binding)) {
                for pos in loc.nodes {
                    let span = Element::from((file.tree.as_ref(), pos)).span;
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
                        SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("file"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("file"),
                        },
                        SelectItem {
                            value: PlanExpression::Column(ExpressionColumn {
                                column: col("span"),
                                alias: SourceAlias::Unwritten,
                            }),
                            name: col("span"),
                        },
                        SelectItem {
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

/// Four real, independently bound rules shared by exact metadata and end-to-end parity tests.
pub(super) fn parity_programs() -> (
    Programs,
    BoundPrograms,
    Dictionary,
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
    build_and_bind(vec![
        r_antijoin,
        r_starts_with,
        r_derived_lower,
        r_unrepresented,
    ])
}

fn build_parity_suite() -> (
    impl ScreenServicePort,
    Programs,
    BoundPrograms,
    Screens,
    Cow<'static, [CellWord]>,
) {
    let (programs, bound, mut owner_dict, kind_words) = parity_programs();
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
    let file_normal = parity_file(
        &programs,
        b"getUser FOO target_fn",
        &[(2_u16, 0, 7), (2_u16, 8, 11), (3_u16, 12, 21)],
    );
    let mut file_partial = parity_file(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_partial.complete.words = ProjectionCoverage::Partial;
    file_partial.complete.kinds = ProjectionCoverage::Partial;
    let mut file_unknown = parity_file(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
    file_unknown.unknown_facts = true;
    let mut file_recovered =
        parity_file(&programs, b"getUser FOO", &[(2_u16, 0, 7), (2_u16, 8, 11)]);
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
    let file_matching_kind = parity_file(&programs, b"target_fn", &[(2_u16, 0, 9)]);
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

struct AcceptTargetFn;
impl IdentifierTest for AcceptTargetFn {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (word, slot) in texts.iter().zip(out.iter_mut()) {
            let text: &str = (*word).into();
            *slot = if text == "target_fn" {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

struct DenyTargetFn;
impl IdentifierTest for DenyTargetFn {
    fn classify(&self, _texts: &[NameText<'_>], out: &mut [WordForm]) {
        out.fill(WordForm::NotIdentifier);
    }
}

#[test]
fn shared_requirements_isolate_disagreeing_classifiers_for_verdict_skip() {
    let (programs, bound, mut dict_accept, _) = parity_programs();
    let mut dict_deny = wiring::dictionaries(Off).layer(ProgramSymbolsView::from(&programs).0);
    let _kinds_deny = intern_kind_words(&mut dict_deny, &KINDS);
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
        word_columns: &[],
        relations: &offers,
    };
    let service = new_screen_service();
    let shared_reqs = ScreenRequirements::for_programs(&programs);
    let admitted = [RuleOrdinal::from(3_u32)];
    let binding = BindingNumber(Count::from(3_usize));
    let file_without_target_word = parity_file(&programs, b"other_fn", &[(2_u16, 0, 8)]);

    // First preparation trusts `target_fn` as an identifier -> skips function file missing `"target_fn"`.
    let screens_accept = with_preparation(&service, &AcceptTargetFn).prepare_screens(
        &programs,
        &shared_reqs,
        &bound,
        &admitted,
        ScreenTarget::Claimed(&lang),
        &mut dict_accept,
    );
    let mut verdicts_accept = [Verdict::Run];
    let mut scratch_accept = ScreenScratch::default();
    with_screen(&service, &file_without_target_word, &mut scratch_accept).contents(
        &screens_accept,
        &[binding],
        &mut verdicts_accept,
    );
    assert_eq!(verdicts_accept, [Verdict::Skip]);

    // Second preparation shares `shared_reqs` and `LanguageNumber(0)` with a denying classifier:
    // it must NOT cross-contaminate and falsely commit `Verdict::Skip`.
    let screens_deny = with_preparation(&service, &DenyTargetFn).prepare_screens(
        &programs,
        &shared_reqs,
        &bound,
        &admitted,
        ScreenTarget::Claimed(&lang),
        &mut dict_deny,
    );
    let mut verdicts_deny = [Verdict::Run];
    let mut scratch_deny = ScreenScratch::default();
    with_screen(&service, &file_without_target_word, &mut scratch_deny).contents(
        &screens_deny,
        &[binding],
        &mut verdicts_deny,
    );
    assert_eq!(
        verdicts_deny,
        [Verdict::Run],
        "denying classifier must not inherit cached word-clause skip from an accepting preparation"
    );
}

#[test]
fn answered_rows_equal_evaluated_rows() {
    let (service, programs, bound, screens, kind_words) = build_parity_suite();
    let files = [
        parity_file(&programs, b"keep_fn", &[(2_u16, 0, 7)]),
        parity_file(&programs, b"getUser", &[(2_u16, 0, 7)]),
        parity_file(&programs, b"FOO", &[(2_u16, 0, 3)]),
        parity_file(&programs, b"target_fn", &[(2_u16, 0, 9)]),
        parity_file(&programs, b"target_fn", &[(3_u16, 0, 9)]),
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

/// Wraps a synthetic single-binding `WitnessProgram` into a minimal `Screens` bundle.
fn single_binding_screens(
    binding: BindingNumber,
    mut program: WitnessProgram,
    need: NeedId,
) -> Screens {
    let root = RootIndex(program.roots.len());
    program.roots.push(need);
    let _prev = program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: Box::new([root]),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    }
}

#[test]
fn text_literal_witness_activates_literal_positions_index() {
    let (service, programs, _bound, screens, _kind_words) = build_parity_suite();
    let file = parity_file(&programs, b"target_fn", &[(2_u16, 0, 9)]);
    let binding = BindingNumber(Count::from(3_usize));
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut scratch).contents(&screens, &[binding], &mut verdicts);
    assert_eq!(verdicts[0], Verdict::Run);
    with_screen(&service, &file, &mut scratch).checks(&screens, &[binding], &mut verdicts);
    assert_eq!(
        verdicts[0],
        Verdict::ExactCandidate,
        "Kind + Text witness intersection must still certify exact match"
    );
    assert_eq!(
        usize::from(ScreenResults::from(&scratch).literal_positions),
        0_usize,
        "Both(Kind, Text) fast path must intersect Kind mask directly without scanning LiteralPosIndex"
    );

    // Standalone Need::Some(Text) checks existence via DistinctWordScan without building LiteralPosIndex.
    let mut standalone = WitnessProgram::empty();
    let text_dom = DomainId(standalone.domains.len());
    standalone
        .domains
        .push(ScreenDomain::Text(PatternText(Box::from("target_fn"))));
    standalone.edges.push(None);
    standalone.syntax_only.push(SyntaxOnlyFlag::SyntaxOnly);
    let need = NeedId(standalone.needs.len());
    standalone.needs.push(ScreenNeed::Some(text_dom));
    let standalone_screens = single_binding_screens(binding, standalone, need);
    let mut standalone_scratch = ScreenScratch::default();
    let mut standalone_verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut standalone_scratch).checks(
        &standalone_screens,
        &[binding],
        &mut standalone_verdicts,
    );
    assert_eq!(
        usize::from(ScreenResults::from(&standalone_scratch).literal_positions),
        0_usize,
        "standalone Need::Some(Text) must use DistinctWordScan without indexing LiteralPosIndex"
    );

    // Positional Parents(Text) still indexes lazily via LiteralPosIndex when positions are required.
    let mut positional = WitnessProgram::empty();
    let pos_text_dom = DomainId(positional.domains.len());
    positional
        .domains
        .push(ScreenDomain::Text(PatternText(Box::from("target_fn"))));
    positional.edges.push(None);
    positional.syntax_only.push(SyntaxOnlyFlag::SyntaxOnly);
    let parents_dom = DomainId(positional.domains.len());
    positional.domains.push(ScreenDomain::Parents(pos_text_dom));
    positional.edges.push(None);
    positional.syntax_only.push(SyntaxOnlyFlag::SyntaxOnly);
    let pos_need = NeedId(positional.needs.len());
    positional.needs.push(ScreenNeed::Some(parents_dom));
    let positional_screens = single_binding_screens(binding, positional, pos_need);
    let mut positional_scratch = ScreenScratch::default();
    let mut positional_verdicts = [Verdict::Run];
    with_screen(&service, &file, &mut positional_scratch).checks(
        &positional_screens,
        &[binding],
        &mut positional_verdicts,
    );
    assert!(
        usize::from(ScreenResults::from(&positional_scratch).literal_positions) > 0_usize,
        "positional Parents(Text) witness must index positions via LiteralPosIndex"
    );
}

fn catalog_plan_relation(relation: Relation) -> PlanRelation {
    let shape = Shape::from(
        crate::scan::service_test::relations(Off)
            .columns(relation)
            .iter()
            .map(|&column| ShapeColumn {
                name: col(<&str>::from(
                    crate::scan::service_test::relations(Off).column_name(column),
                )),
                kind: crate::scan::service_test::relations(Off).kind(column),
            })
            .collect::<Vec<_>>(),
    );
    PlanRelation {
        name: RelationName::from(
            <&str>::from(crate::scan::service_test::relations(Off).name(relation)).to_owned(),
        ),
        source: RelationSource::Catalog(relation),
        shape,
    }
}

fn c3a_linked_language() -> LinkedLanguage {
    LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from("c3a-test".to_owned()),
            kinds: KINDS
                .iter()
                .map(|&name| KindWord::from(name.to_owned()))
                .collect(),
            fields: vec![ryo_relations::description::types::FieldWord::from(
                "body".to_owned(),
            )],
            fixed: Vec::new(),
        },
        supplies: vec![
            ryo_programs::load::types::RelationSupply {
                relation: Relation::SyntaxTree,
                supply: ryo_programs::load::types::Supply::Tree,
            },
            ryo_programs::load::types::RelationSupply {
                relation: Relation::SyntaxChild,
                supply: ryo_programs::load::types::Supply::Tree,
            },
            ryo_programs::load::types::RelationSupply {
                relation: Relation::Comment,
                supply: ryo_programs::load::types::Supply::Filled,
            },
            ryo_programs::load::types::RelationSupply {
                relation: Relation::CallArgument,
                supply: ryo_programs::load::types::Supply::Filled,
            },
        ],
        declares: Vec::new(),
    }
}

fn build_and_bind_c3a(
    relations: &[Relation],
    rules: Vec<PlannedRule>,
) -> (
    Programs,
    BoundPrograms,
    Dictionary,
    Cow<'static, [CellWord]>,
) {
    let lower = wiring::lower_service(Off);
    let prepare = crate::scan::service_test::test_prepare();
    let indices: HashMap<RuleOrdinal, Count> = rules
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.rule, Count::from(idx)))
        .collect();
    let plan = Plan {
        relations: relations
            .iter()
            .copied()
            .map(catalog_plan_relation)
            .collect(),
        rules,
        unplanned: Vec::new(),
        indices,
    };
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let load_kinds = intern_kind_words(&mut dict, &KINDS);
    let (mut entries, mut worker_rules) = (Vec::new(), Vec::new());
    for (idx, rule) in plan.rules.iter().enumerate() {
        let wr = WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(idx)),
            slice: BindingSlice::Ordinary,
        };
        let graph = lower.logical(&plan, core::slice::from_ref(&wr));
        let lists = LogicalInputs::from(&graph);
        let prepared = prepare
            .prepare(&lower.program(&lists), &load_kinds, &mut dict)
            .expect("prepare rule");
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
    let frozen = dict_service.freeze(dict);
    let mut owner_dict = wiring::dictionaries(Off).layer(&frozen);
    let kind_words = intern_kind_words(&mut owner_dict, &KINDS);
    let programs = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: entries,
    });
    let binder = ryo_programs::bind::factory::new(
        wiring::lower_service(Off),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        crate::scan::service_test::test_prepare(),
        ryo_programs::bind::concepts::classification::factory::new(
            crate::scan::service_test::relations(Off),
            wiring::dictionaries(Off),
            Off,
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(Off),
        wiring::dictionaries(Off),
        Off,
    );
    let linked = c3a_linked_language();
    let bound = BindServicePort::bind(
        &binder,
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &worker_rules,
            kind_words: &kind_words,
        },
        &mut owner_dict,
    );
    (programs, bound, owner_dict, kind_words)
}

fn prepare_c3a_screens(
    service: &impl ScreenServicePort,
    programs: &Programs,
    bound: &BoundPrograms,
    admitted: &[RuleOrdinal],
    owner_dict: &mut Dictionary,
) -> Screens {
    let kind_names: Vec<NameText<'static>> =
        KINDS.iter().map(|&kind| NameText::from(kind)).collect();
    let field_names: Vec<NameText<'static>> = vec![NameText::from(""), NameText::from("body")];
    let offers = [
        RelationOffer {
            relation: Relation::SyntaxTree,
            offered: Offered {
                numbered: Numbering::Numbered,
                expands: Expansions::Excluded,
                available: Availability::Available,
                absent: Presence::Absent,
            },
        },
        RelationOffer {
            relation: Relation::SyntaxChild,
            offered: Offered {
                numbered: Numbering::Numbered,
                expands: Expansions::Excluded,
                available: Availability::Available,
                absent: Presence::Absent,
            },
        },
        RelationOffer {
            relation: Relation::Comment,
            offered: Offered {
                numbered: Numbering::Unnumbered,
                expands: Expansions::Excluded,
                available: Availability::Available,
                absent: Presence::Present,
            },
        },
        RelationOffer {
            relation: Relation::CallArgument,
            offered: Offered {
                numbered: Numbering::Numbered,
                expands: Expansions::Excluded,
                available: Availability::Available,
                absent: Presence::Present,
            },
        },
    ];
    let lang = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &kind_names,
        fields: &field_names,
        word_columns: &[],
        relations: &offers,
    };
    let reqs = ScreenRequirements::for_programs(programs);
    with_preparation(service, &PARITY_IDENTIFIERS).prepare_screens(
        programs,
        &reqs,
        bound,
        admitted,
        ScreenTarget::Claimed(&lang),
        owner_dict,
    )
}

#[derive(Clone, Copy)]
struct OneCommentReader {
    text_word: CellWord,
}

#[derive(Clone, Copy)]
struct OneCommentCursor {
    word: CellWord,
}

impl ColumnRead for OneCommentCursor {
    fn at(&self, _: RowNumber) -> CellWord {
        self.word
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

impl StoredRead for OneCommentReader {
    fn width(&self) -> Count {
        Count::from(5_usize)
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        crate::scan::service_test::relations(Off)
            .kinds(Relation::Comment)
            .get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(CellKind::Symbol)
    }
    fn rows(&self) -> RowCount {
        RowCount::from(1_usize)
    }
    fn cell(&self, _: RowNumber, column: ColumnNumber) -> CellWord {
        if u32::from(column) == 1_u32 {
            self.text_word
        } else {
            CellWord::from(0_u64)
        }
    }
}

impl TableColumns for OneCommentReader {
    type Cursor<'c> = OneCommentCursor;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        OneCommentCursor {
            word: self.cell(RowNumber::from(0_u32), column),
        }
    }
}

#[derive(Clone, Copy)]
enum GuardReader {
    Empty,
    One(OneCommentReader),
}

#[derive(Clone, Copy)]
enum GuardCursor {
    Empty,
    One(OneCommentCursor),
}

impl ColumnRead for GuardCursor {
    fn at(&self, row: RowNumber) -> CellWord {
        match self {
            Self::Empty => CellWord::from(0_u64),
            Self::One(cur) => cur.at(row),
        }
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

impl StoredRead for GuardReader {
    fn width(&self) -> Count {
        Count::from(5_usize)
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        crate::scan::service_test::relations(Off)
            .kinds(Relation::Comment)
            .get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(CellKind::Symbol)
    }
    fn rows(&self) -> RowCount {
        match self {
            Self::Empty => RowCount::from(0_usize),
            Self::One(_) => RowCount::from(1_usize),
        }
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        match self {
            Self::Empty => CellWord::from(0_u64),
            Self::One(reader) => reader.cell(row, column),
        }
    }
}

impl TableColumns for GuardReader {
    type Cursor<'c> = GuardCursor;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        match self {
            Self::Empty => GuardCursor::Empty,
            Self::One(reader) => GuardCursor::One(reader.column(column)),
        }
    }
}

fn project_id_file_span() -> SelectedColumns {
    SelectedColumns::Items(
        vec![
            SelectItem {
                value: PlanExpression::Column(ExpressionColumn {
                    column: col("id"),
                    alias: SourceAlias::Unwritten,
                }),
                name: col("id"),
            },
            SelectItem {
                value: PlanExpression::Column(ExpressionColumn {
                    column: col("file"),
                    alias: SourceAlias::Unwritten,
                }),
                name: col("file"),
            },
            SelectItem {
                value: PlanExpression::Column(ExpressionColumn {
                    column: col("span"),
                    alias: SourceAlias::Unwritten,
                }),
                name: col("span"),
            },
        ]
        .into(),
    )
}

#[test]
fn c3a_lazy_antijoin_skips_rhs_when_left_is_not_exact() {
    // Left has a residual `text != "keep"` predicate -> `left.exact.is_none()`.
    // RHS reads `Comment` with a regex `matches(text, "suppress_me")`.
    let residual_cond = PlanExpression::And(ExpressionPair {
        left: Box::new(col_eq("kind", "function")),
        right: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::NotEqual,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: col("text"),
                alias: SourceAlias::Unwritten,
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                LiteralText::from("keep".to_owned()),
            ))),
        })),
    });
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)), // SyntaxTree
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(residual_cond.into()),
            ),
            OperatorCall::Base(RelationInput::from(1_u32)), // Comment
            sel(
                2,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::Matches, "text", "suppress_me").into()),
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(1),
                right: StepNumber::from(3),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
        ],
        4,
    );
    let (programs, bound, mut owner_dict, _) =
        build_and_bind_c3a(&[Relation::SyntaxTree, Relation::Comment], vec![rule]);
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(0_usize),
        "residual Select left must NOT certify"
    );
    assert!(
        screens.program.facts.is_empty(),
        "lazy Antijoin with non-exact left must NOT register RHS FactSlots: {:?}",
        screens.program.facts
    );
    assert!(
        screens.program.patterns.is_empty(),
        "lazy Antijoin with non-exact left must NOT compile RHS regex patterns"
    );
    assert!(
        ScreenPlan::from(&screens).asked_first.is_empty(),
        "tail-only RHS Comment must NEVER appear in asked_first"
    );
}

fn screen_single_binding(
    service: &impl ScreenServicePort,
    screens: &Screens,
    binding: BindingNumber,
    file: &ParityFile<impl InternServicePort<Instruments = Off>, impl TreeReadServicePort>,
    scratch: &mut ScreenScratch,
) -> Verdict {
    let mut verdicts = [Verdict::Run];
    with_screen(service, file, scratch).contents(screens, &[binding], &mut verdicts);
    with_screen(service, file, scratch).checks(screens, &[binding], &mut verdicts);
    verdicts[0]
}

#[test]
fn c3a_guarded_antijoin_certifies_when_guard_empty_and_falls_back_when_occupied_or_partial() {
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "function").into()),
            ),
            OperatorCall::Base(RelationInput::from(1_u32)),
            sel(
                2,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::Matches, "text", "ignore_marker").into()),
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(1),
                right: StepNumber::from(3),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
        ],
        4,
    );
    let (programs, bound, mut owner_dict, _) =
        build_and_bind_c3a(&[Relation::SyntaxTree, Relation::Comment], vec![rule]);
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(1_usize)
    );
    assert_eq!(ScreenPlan::from(&screens).asked_first, []);
    let binding = BindingNumber(Count::from(0_usize));

    let mut file = parity_file(&programs, b"fn_body", &[(2_u16, 0, 7)]);
    let _: TextId = wiring::dictionaries(Off)
        .intern(&mut file.dict, TextBytes::from(b"ignore_marker".as_slice()));
    let mut scratch = ScreenScratch::default();
    assert_eq!(
        screen_single_binding(&service, &screens, binding, &file, &mut scratch),
        Verdict::ExactCandidate
    );
    let certified_positions: Vec<u32> = LocatedNodesIter::from((&scratch, &screens, binding))
        .flat_map(|loc| loc.nodes.into_iter().map(u32::from).collect::<Vec<_>>())
        .collect();
    assert_eq!(certified_positions, vec![1_u32]);

    file.comment_text = Some(b"ignore_marker");
    assert_eq!(
        screen_single_binding(&service, &screens, binding, &file, &mut scratch),
        Verdict::Run
    );

    file.comment_text = None;
    file.comment_partial = Presence::Present;
    assert_eq!(
        screen_single_binding(&service, &screens, binding, &file, &mut scratch),
        Verdict::Run
    );
}

fn short_circuited_fallible_rhs_rule(ord: u32) -> PlannedRule {
    let join_rhs = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(4),
                alias: SourceAlias::Written("r".to_owned().into()),
            },
            SelectSource {
                step: StepNumber::from(2),
                alias: SourceAlias::Written("l".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                value: PlanExpression::Column(ExpressionColumn {
                    column: col("id"),
                    alias: SourceAlias::Written("l".to_owned().into()),
                }),
                name: col("id"),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("file"),
                    alias: SourceAlias::Written("l".to_owned().into()),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("file"),
                    alias: SourceAlias::Written("r".to_owned().into()),
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    local_rule(
        ord,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "function").into()),
            ),
            OperatorCall::SpanBounds(
                ryo_operators::operator_catalog::types::SpanBoundsArguments {
                    from: StepNumber::from(1),
                    span: col("span"),
                    start_output: col("begin"),
                    end_output: col("finish"),
                },
            ),
            OperatorCall::Base(RelationInput::from(1_u32)),
            sel(
                3,
                SelectedColumns::All,
                RowCondition::Tested(col_fn(Function::Matches, "text", "ignore_marker").into()),
            ),
            join_rhs,
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(1),
                right: StepNumber::from(5),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
        ],
        6,
    )
}

#[test]
fn c3a_guarded_antijoin_rejects_live_fallible_rhs_and_allows_short_circuited_rhs() {
    let rule_live_fault = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "function").into()),
            ),
            OperatorCall::SpanBounds(
                ryo_operators::operator_catalog::types::SpanBoundsArguments {
                    from: StepNumber::from(1),
                    span: col("span"),
                    start_output: col("begin"),
                    end_output: col("finish"),
                },
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(1),
                right: StepNumber::from(2),
                left_on: vec![col("id")],
                right_on: vec![col("id")],
            }),
        ],
        3,
    );
    let rule_short_circuit = short_circuited_fallible_rhs_rule(1);
    let (programs, bound, mut owner_dict, _) = build_and_bind_c3a(
        &[Relation::SyntaxTree, Relation::Comment],
        vec![rule_live_fault, rule_short_circuit],
    );
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(1_usize)
    );
    let has_cert = |binding: BindingNumber| {
        screens
            .program
            .by_binding
            .get(&binding)
            .is_some_and(|plan| {
                plan.roots
                    .iter()
                    .any(|root| screens.program.exact.iter().any(|cert| cert.root == *root))
            })
    };
    assert!(!has_cert(BindingNumber(Count::from(0_usize))));
    assert!(has_cert(BindingNumber(Count::from(1_usize))));
}

#[test]
fn c3a_semijoin_parent_edge_certifies_only_when_probed() {
    let make_parent_edge_rule = |ord: u32, probe: ProbeMark| {
        let join = OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    step: StepNumber::from(1), // function nodes
                    alias: SourceAlias::Written("p".to_owned().into()),
                },
                SelectSource {
                    step: StepNumber::from(3), // edges with field = "body"
                    alias: SourceAlias::Written("e".to_owned().into()),
                },
            ],
            columns: SelectedColumns::Items(
                vec![
                    SelectItem {
                        value: PlanExpression::Column(ExpressionColumn {
                            column: col("id"),
                            alias: SourceAlias::Written("p".to_owned().into()),
                        }),
                        name: col("id"),
                    },
                    SelectItem {
                        value: PlanExpression::Column(ExpressionColumn {
                            column: col("file"),
                            alias: SourceAlias::Written("p".to_owned().into()),
                        }),
                        name: col("file"),
                    },
                    SelectItem {
                        value: PlanExpression::Column(ExpressionColumn {
                            column: col("span"),
                            alias: SourceAlias::Written("p".to_owned().into()),
                        }),
                        name: col("span"),
                    },
                ]
                .into(),
            ),
            condition: RowCondition::Tested(
                PlanExpression::Compare(RowComparison {
                    comparator: Comparator::Equal,
                    left: Box::new(PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Written("p".to_owned().into()),
                    })),
                    right: Box::new(PlanExpression::Column(ExpressionColumn {
                        column: col("parent"),
                        alias: SourceAlias::Written("e".to_owned().into()),
                    })),
                })
                .into(),
            ),
            probe,
            count: CountMark::Unmarked,
        });
        local_rule(
            ord,
            vec![
                OperatorCall::Base(RelationInput::from(0_u32)), // 0: SyntaxTree
                sel(
                    0,
                    project_id_file_span(),
                    RowCondition::Tested(col_eq("kind", "function").into()),
                ), // 1: parents
                OperatorCall::Base(RelationInput::from(1_u32)), // 2: SyntaxChild
                sel(
                    2,
                    SelectedColumns::All,
                    RowCondition::Tested(col_eq("field", "body").into()),
                ), // 3: edges
                join,
            ],
            4,
        )
    };
    let r_probed = make_parent_edge_rule(0, ProbeMark::Probed(1.into()));
    let r_unprobed = make_parent_edge_rule(1, ProbeMark::Unmarked);
    let (programs, bound, mut owner_dict, _) = build_and_bind_c3a(
        &[Relation::SyntaxTree, Relation::SyntaxChild],
        vec![r_probed, r_unprobed],
    );
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(1_usize),
        "only ProbeMark::Probed(edge_in) parent-edge semijoin may certify"
    );
}

#[test]
fn c3a_tail_engine_relation_rhs_refuses_cert_without_poisoning_slot() {
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "function").into()),
            ),
            OperatorCall::Base(RelationInput::from(1_u32)),
            sel(
                2,
                SelectedColumns::All,
                RowCondition::Tested(col_eq("text", "zzz").into()),
            ),
            OperatorCall::Antijoin(AntijoinArguments {
                left: StepNumber::from(1),
                right: StepNumber::from(3),
                left_on: vec![col("file")],
                right_on: vec![col("file")],
            }),
        ],
        4,
    );
    let (programs, bound, mut owner_dict, _) = build_and_bind_c3a(
        &[Relation::SyntaxTree, Relation::FilesystemLine],
        vec![rule],
    );
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(0_usize)
    );
    assert_eq!(screens.program.facts, []);
    assert_eq!(ScreenPlan::from(&screens).asked_first, []);
}

fn aliased_col(alias: &str, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        column: col(name),
        alias: SourceAlias::Written(alias.to_owned().into()),
    })
}

fn aliased_item(alias: &str, src: &str, out: &str) -> SelectItem {
    SelectItem {
        value: aliased_col(alias, src),
        name: col(out),
    }
}

fn domain_contains_fact_scalar(program: &WitnessProgram, root: DomainId) -> Presence {
    let mut stack = vec![root];
    while let Some(dom_id) = stack.pop() {
        match program.domains.get(dom_id.0) {
            Some(ScreenDomain::FactScalar { .. }) => return Presence::Present,
            Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                stack.push(*left);
                stack.push(*right);
            }
            Some(
                ScreenDomain::Parents(inner)
                | ScreenDomain::Children(inner)
                | ScreenDomain::Ancestors(inner)
                | ScreenDomain::Descendants(inner)
                | ScreenDomain::SameSpan(inner),
            ) => {
                stack.push(*inner);
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::NonEmptyText
                | ScreenDomain::TextMatching { .. }
                | ScreenDomain::Fact { .. }
                | ScreenDomain::FactMatching { .. },
            )
            | None => {}
        }
    }
    Presence::Absent
}

#[test]
fn c3a_parent_edge_join_projecting_parent_never_fabricates_edge_columns() {
    let join1 = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(1),
                alias: SourceAlias::Written("p".to_owned().into()),
            },
            SelectSource {
                step: StepNumber::from(2),
                alias: SourceAlias::Written("e".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                aliased_item("p", "id", "id"),
                aliased_item("p", "file", "file"),
                aliased_item("p", "span", "span"),
                aliased_item("e", "parent", "parent"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased_col("p", "id")),
                right: Box::new(aliased_col("e", "parent")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let join2 = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(3),
                alias: SourceAlias::Written("s".to_owned().into()),
            },
            SelectSource {
                step: StepNumber::from(1),
                alias: SourceAlias::Written("m".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                aliased_item("m", "id", "id"),
                aliased_item("m", "file", "file"),
                aliased_item("m", "span", "span"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased_col("s", "parent")),
                right: Box::new(aliased_col("m", "id")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "root").into()),
            ),
            OperatorCall::Base(RelationInput::from(1_u32)),
            join1,
            join2,
        ],
        4,
    );
    let (programs, bound, mut owner_dict, _) =
        build_and_bind_c3a(&[Relation::SyntaxTree, Relation::SyntaxChild], vec![rule]);
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    let file = parity_file(&programs, b"child", &[(2_u16, 0, 5)]);
    let mut scratch = ScreenScratch::default();
    let verdict = screen_single_binding(
        &service,
        &screens,
        BindingNumber(Count::from(0_usize)),
        &file,
        &mut scratch,
    );
    assert_ne!(
        verdict,
        Verdict::Skip,
        "parent-projected edge join must not fabricate (parent, parent) EdgeColumns and falsely Skip"
    );
}

#[test]
fn c3a_step_test_coverage_rejects_dropped_same_arity_conjunct() {
    let huge = "x".repeat(17_000_usize);
    let in_list = |first: &str, second: &str| {
        PlanExpression::In(ExpressionPair {
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: col("text"),
                alias: SourceAlias::Unwritten,
            })),
            right: Box::new(PlanExpression::List(vec![
                PlanExpression::Literal(PlanConstant::Text(LiteralText::from(first.to_owned()))),
                PlanExpression::Literal(PlanConstant::Text(LiteralText::from(second.to_owned()))),
            ])),
        })
    };
    let cond = PlanExpression::And(ExpressionPair {
        left: Box::new(in_list("a", "q")),
        right: Box::new(in_list("b", &huge)),
    });
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(0, project_id_file_span(), RowCondition::Tested(cond.into())),
        ],
        1,
    );
    let (programs, bound, mut owner_dict, _) =
        build_and_bind_c3a(&[Relation::SyntaxTree], vec![rule]);
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(0_usize),
        "oversized dropped conjunct must NOT falsely match an earlier same-arity StepTest"
    );
}

#[test]
fn c3a_two_source_select_scalar_filter_after_join_narrows_certified_domain() {
    let cond = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(aliased_col("n", "id")),
            right: Box::new(aliased_col("a", "expression")),
        })),
        right: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::Greater,
            left: Box::new(aliased_col("a", "position")),
            right: Box::new(PlanExpression::Number(PlanNumber::Whole(
                WholeNumber::from(0_i64),
            ))),
        })),
    });
    let join = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0),
                alias: SourceAlias::Written("n".to_owned().into()),
            },
            SelectSource {
                step: StepNumber::from(1),
                alias: SourceAlias::Written("a".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                aliased_item("n", "id", "id"),
                aliased_item("n", "file", "file"),
                aliased_item("n", "span", "span"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            OperatorCall::Base(RelationInput::from(1_u32)),
            join,
        ],
        2,
    );
    let (programs, bound, mut owner_dict, _) =
        build_and_bind_c3a(&[Relation::SyntaxTree, Relation::CallArgument], vec![rule]);
    let service = new_screen_service();
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner_dict,
    );
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(1_usize)
    );
    let cert = &screens.program.exact[0];
    assert_eq!(
        domain_contains_fact_scalar(&screens.program, cert.nodes),
        Presence::Present,
        "certified SameNode domain must include FactScalar filter appearing after join conjunct"
    );
}

/// Analyze the plan normally, but require evaluation even for a proven root.
struct EvaluateAll<A>(A, Arc<AtomicUsize>);

impl<A: RelationFactsServicePort> RelationFactsServicePort for EvaluateAll<A> {
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.0.scope_of(relation)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.0.fact_form(relation)
    }
}
impl<A: SourceMetadataServicePort> SourceMetadataServicePort for EvaluateAll<A> {
    fn operator_name(&self, call: &OperatorCall) -> OperatorName {
        self.0.operator_name(call)
    }
    fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage {
        self.0.covers_own_tree(relation, expands)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.0.tree_reading(relation)
    }
    fn key_column_for(&self, relation: Relation, form: FactForm) -> FactKeyColumn {
        self.0.key_column_for(relation, form)
    }
}
impl<A: ColumnAnalysisServicePort> ColumnAnalysisServicePort for EvaluateAll<A> {
    fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Proof<SourceColumnInfo> {
        self.0.find_source_column(plan, source, name)
    }
    fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Proof<CellKind> {
        self.0.input_column_kind(plan, source, column)
    }
    fn trace_column_provenance(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        self.0
            .trace_column_provenance(plan, node, input, column, offers)
    }
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        anchor: crate::screen::concepts::exact::types::NodeColumnAnchor,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment {
        self.0
            .domain_column_alignment(plan, node, input, test_column, anchor, offers)
    }
}
struct EvaluateAllRequirements<'a, A, W>(&'a A, &'a W);
impl<'a, A, W> From<(&'a EvaluateAll<A>, &'a W)> for EvaluateAllRequirements<'a, A, W> {
    fn from((owner, classifier): (&'a EvaluateAll<A>, &'a W)) -> Self {
        Self(&owner.0, classifier)
    }
}
impl<A: ExactServicePort, W: IdentifierTest> BindingRequirementsServicePort
    for EvaluateAllRequirements<'_, A, W>
{
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        A::Requirements::from((self.0, self.1)).derive_binding_requirements(
            programs,
            requirements,
            bound,
            admitted,
            target,
        )
    }
}
impl<A: ExactRowsServicePort> ExactRowsServicePort for EvaluateAll<A> {
    fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Proof<ExactRowState> {
        self.0.source_exact_row(source, node_domain, program)
    }
    fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[&ExactRowState],
    ) -> Proof<ExactRowState> {
        self.0
            .propagate_exact_row(plan, node, node_domain, input_rows)
    }
}
impl<A: ProjectExactServicePort> ProjectExactServicePort for EvaluateAll<A> {
    fn project_exact_from_input(
        &self,
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Proof<ExactRowState> {
        self.0.project_exact_from_input(plan, spec)
    }
    fn project_exact_same_node(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Proof<ExactRowState> {
        self.0
            .project_exact_same_node(plan, node, inputs, out_domain, guard, extra_facts)
    }
}
impl<A: ExactServicePort> ExactServicePort for EvaluateAll<A> {
    type Requirements<'a, W>
        = EvaluateAllRequirements<'a, A, W>
    where
        Self: 'a,
        W: IdentifierTest + 'a;
    fn build_certificate(
        &self,
        program: &WitnessProgram,
        root: RootIndex,
        row: &ExactRowState,
    ) -> Proof<RootCertificate> {
        if matches!(
            self.0.build_certificate(program, root, row),
            Proof::Proven(_)
        ) {
            let _previous = self.1.fetch_add(1, Ordering::Relaxed);
        }
        Proof::Unproven
    }
}

#[test]
fn selected_analysis_can_withhold_a_valid_root_certificate() {
    let rule = local_rule(
        0,
        vec![
            OperatorCall::Base(RelationInput::from(0_u32)),
            sel(
                0,
                project_id_file_span(),
                RowCondition::Tested(col_eq("kind", "function").into()),
            ),
        ],
        1,
    );
    let (programs, bound, mut owner, _) = build_and_bind_c3a(&[Relation::SyntaxTree], vec![rule]);
    let baseline = new_screen_service();
    let certified = prepare_c3a_screens(
        &baseline,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner,
    );
    assert_eq!(
        ScreenPlan::from(&certified).certified_roots,
        Count::from(1_usize)
    );
    let file = parity_file(&programs, b"fn_body", &[(2_u16, 0, 7)]);
    let binding = BindingNumber(Count::from(0_usize));
    assert_eq!(
        screen_single_binding(
            &baseline,
            &certified,
            binding,
            &file,
            &mut ScreenScratch::default()
        ),
        Verdict::ExactCandidate
    );
    let withheld = Arc::new(AtomicUsize::default());
    let service = with_analysis(EvaluateAll(catalog_exact(), Arc::clone(&withheld)));
    let screens = prepare_c3a_screens(
        &service,
        &programs,
        &bound,
        &[RuleOrdinal::from(0_u32)],
        &mut owner,
    );
    assert_eq!(withheld.load(Ordering::Relaxed), 1);
    assert_eq!(
        ScreenPlan::from(&screens).certified_roots,
        Count::from(0_usize)
    );
    assert_eq!(
        screen_single_binding(
            &service,
            &screens,
            binding,
            &file,
            &mut ScreenScratch::default()
        ),
        Verdict::Run
    );
}

#[test]
fn screen_service_contract() {
    let patterns = super::concepts::word_patterns::factory::new(wiring::compare(Off), Off);
    check(&super::factory::new(
        super::concepts::cost::factory::new(
            super::concepts::compact::factory::new(Off),
            Count::from,
            Off,
        ),
        crate::screen::concepts::clause_binding::factory::new(wiring::dictionaries(Off), Off),
        crate::screen::concepts::clauses::factory::new(Off),
        crate::screen::concepts::witness_run::factory::new(
            crate::screen::concepts::probe::factory::new(Off),
            crate::screen::concepts::fact_words::factory::new(
                crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
                Off,
            ),
            Off,
        ),
        super::concepts::compile::factory::new(
            patterns,
            catalog_exact(),
            ryo_relations::description::factory::new(Off),
            Off,
        ),
        super::concepts::roots::factory::new(Off),
        Off,
    ));
}

fn check(service: &impl ScreenServicePort) {
    let load_dict_service = wiring::dictionaries(Off);
    let mut load_dict = load_dict_service.layer(&FrozenDictionary::default());
    let absent = load_dict_service.reserve(&mut load_dict, TextBytes::from(b"".as_slice()));
    let frozen = load_dict_service.freeze(load_dict);
    let mut owner_dict = wiring::dictionaries(Off).layer(&frozen);
    let programs = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: Vec::new(),
        bindings: Vec::<BindEntry>::new(),
    });
    let reqs = ScreenRequirements::for_programs(&programs);
    assert_eq!(
        with_preparation(service, &PARITY_IDENTIFIERS)
            .prepare_screens(
                &programs,
                &reqs,
                &bound,
                &[],
                ScreenTarget::Unclaimed,
                &mut owner_dict,
            )
            .requirement_programs,
        Count::from(0_usize)
    );
    let file = BlankFile {
        tree: wiring::trees(Off).empty(),
    };
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(0_usize));
    let mut clauses = ClauseTable::default();
    let _old = clauses.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([]),
            crossings: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let mut preliminary = [Verdict::Run];
    let expected_preliminary = [Verdict::Skip];
    assert_ne!(preliminary, expected_preliminary);
    with_screen(service, &file, &mut scratch).contents(&screens, &[binding], &mut preliminary);
    assert_eq!(preliminary, expected_preliminary);

    let late_binding = BindingNumber(Count::from(4_usize));
    let mut program = WitnessProgram::empty();
    let root = RootIndex(program.roots.len());
    program.roots.push(NEED_EMPTY);
    let _previous = program.by_binding.insert(
        late_binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: vec![root].into_boxed_slice(),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Present,
        },
    );
    let late_screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let mut after_fill = [Verdict::Run];
    let expected_after_fill = [Verdict::DeferredEmpty];
    assert_ne!(after_fill, expected_after_fill);
    with_screen(service, &file, &mut scratch).checks(
        &late_screens,
        &[late_binding],
        &mut after_fill,
    );
    assert_eq!(after_fill, expected_after_fill);
}

fn with_clauses<'a, S, F>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F>
where
    S: ClausesServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}

fn with_witness_run<'a, S, F>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F>
where
    S: WitnessRunServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}

fn with_screen<'a, S, F>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F>
where
    S: ScreenServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}

struct NoFill;
impl<T, W> From<(&mut EvalInputs<'_, T>, W, &mut Dictionary)> for NoFill {
    fn from(_: (&mut EvalInputs<'_, T>, W, &mut Dictionary)) -> Self {
        Self
    }
}
impl RelationFillServicePort for NoFill {
    fn fill(self, _: RelationInput, _: &Demand) -> Result<(), OperatorFault> {
        Ok(())
    }
}

pub(crate) fn cleanup<'a, S>(owner: &'a S, buffers: &'a mut ScreenScratch) -> S::Cleanup<'a>
where
    S: ScreenServicePort,
{
    S::Cleanup::from((owner, buffers))
}

fn with_preparation<'a, S, W>(owner: &'a S, classifier: &'a W) -> S::Preparation<'a, W>
where
    S: ScreenServicePort,
    W: IdentifierTest,
{
    S::Preparation::from((owner, classifier))
}
