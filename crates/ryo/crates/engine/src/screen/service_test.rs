//! Tests for `ScreenService`, shared preparation, two-pass screening, and outcome recording.

mod store;
pub(super) use store::fixtures as fake_store;

use super::concepts::clauses::service::ClausesService;
use super::concepts::clauses::types::ClauseTable;
use super::concepts::compile::types::{BindingWitnessPlan, NEED_EMPTY, RootIndex, WitnessProgram};
use super::concepts::cost::service::PriceService;
use super::concepts::evaluate::service::WitnessRunService;
use super::interface::{Screen as _, ScreenFile};
use super::service::{ScreenEnv, ScreenService};
use super::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens, ScreensState, Verdict,
    WordMatch, WordScan,
};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::FxHashMap;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{CompareService, FrontierPlace, RuleOrdinal};
use ryo_plan::BindingNumber;
use ryo_programs::{BindEntry, LoadEntry};
use ryo_relations::{CatalogService, DescriptionService, Relation};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, StoredRead,
    TableColumns,
};
use ryo_tree::{FileTree, Presence};
use std::collections::BTreeMap;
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
    fn read_in_part(&self) -> &[Relation] {
        &[]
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
    ScreenService::<TestEnv>::new(
        PriceService::new(kit.clone()),
        ClausesService::new(kit.clone()),
        WitnessRunService::new(kit.clone()),
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        kit.clone(),
    )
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
    let reqs = ScreenRequirements::default();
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
    let root = RootIndex(program.as_ref().roots.len());
    program.as_mut().roots.push(NEED_EMPTY);
    let _old = program.as_mut().by_binding.insert(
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
    let screens = Screens::from(ScreensState {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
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

mod parity;
