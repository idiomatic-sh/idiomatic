//! Tests for `WitnessRunService`, recovered parses, partial reads, absences, and exact certificates.

use super::interface::WitnessRun as _;
use super::service::WitnessRunService;
use crate::screen::concepts::clauses::types::ClauseTable;
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, CrossingDomainRoot, DomainId, ExactEligibility, FactAvailability, FactSlot,
    NEED_EMPTY, NeedId, RootCertificate, RootIndex, ScreenDomain, ScreenNeed, WitnessFact,
    WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, Occupancy, ParseRecovery, PositionWords, ProjectionCoverage,
    RowsKnown, ScreenScratch, ScreenWord, Screens, ScreensState, Verdict, WordMatch, WordScan,
};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{FrontierPlace, InputNumber, RuleOrdinal};
use ryo_plan::BindingNumber;
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_symbols::{TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, Offset, Position, RowCount, RowNumber,
    StoredRead, TableColumns,
};
use ryo_tree::{FieldCode, FileTree, KindBits, Presence, TreeWrite as _};

#[derive(Clone, Copy)]
struct EmptyReader;
#[derive(Clone, Copy)]
struct EmptyCursor;
impl ColumnRead for EmptyCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl StoredRead for EmptyReader {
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
impl TableColumns for EmptyReader {
    type Cursor<'c> = EmptyCursor;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        EmptyCursor
    }
}

struct MockWitnessFile {
    tree: FileTree,
    parse: ParseRecovery,
    words: Option<Vec<TextId>>,
    partials: Vec<Relation>,
    fact_rows_unknown: bool,
    domain_demand: DomainDemand,
}

impl ScreenFile for MockWitnessFile {
    type Tree = FileTree;
    type Reader<'r> = EmptyReader;

    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(b"demo".as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/demo.ext")
    }
    fn parse(&self) -> ParseRecovery {
        self.parse
    }
    fn words(&self) -> PositionWords<'_> {
        match &self.words {
            Some(ids) => PositionWords::Projected(ids),
            None => PositionWords::NotProjected,
        }
    }
    fn complete(&self) -> Completeness {
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        }
    }
    fn read_in_part(&self) -> &[Relation] {
        &self.partials
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        RowsKnown::Unknown
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        if self.fact_rows_unknown {
            Facts::Unknown
        } else {
            Facts::Rows(EmptyReader)
        }
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        _test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        WordScan::Unknown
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
        self.domain_demand
    }
}

fn tree_with_kind(kind: u16) -> FileTree {
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(8_usize));
    writer.enter_node(
        KindBits::from(kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    tree
}

fn fixture_screens() -> Screens {
    let rel = CatalogService.all().first().copied();
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
    if let Some(relation) = rel {
        state.facts.push(WitnessFact {
            relation,
            family: WitnessFamily::Fact,
            key_column: None,
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Ineligible,
        });
    }
    let fact_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::RowExists(FactSlot(0_usize)));
    let fact_root = RootIndex(state.roots.len());
    state.roots.push(fact_need);

    let kind_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(5_u16)));
    let kind_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_dom));
    let exact_root = RootIndex(state.roots.len());
    state.roots.push(kind_need);
    state.exact.push(RootCertificate {
        root: exact_root,
        nodes: kind_dom,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: vec![LocationColumn::File, LocationColumn::Span].into_boxed_slice(),
    });
    let _old1 = state.by_binding.insert(
        BindingNumber(Count::from(1_usize)),
        BindingWitnessPlan {
            rule: RuleOrdinal::from(1_u32),
            roots: vec![fact_root].into_boxed_slice(),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: rel.into_iter().collect(),
            has_late_reads: Presence::Absent,
        },
    );
    let _old2 = state.by_binding.insert(
        BindingNumber(Count::from(2_usize)),
        BindingWitnessPlan {
            rule: RuleOrdinal::from(2_u32),
            roots: vec![exact_root].into_boxed_slice(),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    Screens::from(ScreensState {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    })
}

#[test]
fn checks_preserves_skip_handles_unknown_facts_and_certifies_exact_candidate() {
    let screens = fixture_screens();
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
        BindingNumber(Count::from(2_usize)),
    ];
    let whole_file = MockWitnessFile {
        tree: tree_with_kind(5_u16),
        parse: ParseRecovery::Whole,
        words: Some(vec![TextId::from(1_u32)]),
        partials: Vec::new(),
        fact_rows_unknown: true,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Skip, Verdict::Run, Verdict::Run];
    service.checks(
        &screens,
        &bindings,
        &whole_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Skip, Verdict::Run, Verdict::ExactCandidate],
        "checks must keep Skip, never skip Facts::Unknown, and certify ExactCandidate"
    );
    let located: Vec<_> = scratch
        .located(&screens, BindingNumber(Count::from(2_usize)))
        .collect();
    assert_eq!(
        located.first().map(|item| item.nodes.occupancy()),
        Some(Occupancy::Occupied),
        "proved NodeSet must be Occupied"
    );
    assert_eq!(
        located
            .first()
            .map(|item| item.nodes.iter().collect::<Vec<_>>()),
        Some(vec![Position::from(0_u32)]),
        "NodeSet must yield node position 0"
    );
}

#[test]
fn recovered_parse_suppresses_witnesses_and_charges_zero_distinct_pairs() {
    let screens = fixture_screens();
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
        BindingNumber(Count::from(2_usize)),
    ];
    let recovered_file = MockWitnessFile {
        tree: tree_with_kind(5_u16),
        parse: ParseRecovery::Recovered,
        words: Some(vec![TextId::from(1_u32)]),
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Skip, Verdict::Run, Verdict::Run];
    service.checks(
        &screens,
        &bindings,
        &recovered_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Skip, Verdict::Run, Verdict::Run],
        "recovered parse must suppress witness checks and keep existing Skip"
    );
    assert_eq!(
        scratch.distinct_pairs(),
        Count::from(0_usize),
        "recovered parse must charge zero distinct_pairs"
    );
}

#[test]
fn cut_binding_respects_projection_domain_demand_for_absent_verdict() {
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
    let alive_root = RootIndex(state.roots.len());
    state.roots.push(NeedId(0_usize));
    let dead_dom_root = RootIndex(state.roots.len());
    state.roots.push(NEED_EMPTY);

    let binding = BindingNumber(Count::from(3_usize));
    let _old = state.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(3_u32),
            roots: vec![alive_root, alive_root].into_boxed_slice(),
            crossing_count: Count::from(2_usize),
            domain_roots: vec![CrossingDomainRoot {
                input: InputNumber::from(0_usize),
                root: dead_dom_root,
            }]
            .into_boxed_slice(),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens::from(ScreensState {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();

    let unneeded = MockWitnessFile {
        tree: FileTree::default(),
        parse: ParseRecovery::Whole,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Run];
    service.checks(&screens, &[binding], &unneeded, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "declined or undemanded projection domain must leave dead-origin bit clear"
    );

    let needed = MockWitnessFile {
        tree: FileTree::default(),
        parse: ParseRecovery::Whole,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Needed,
    };
    service.checks(&screens, &[binding], &needed, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Absent],
        "demanded dead origin with one surviving crossing must yield Absent"
    );
    assert_eq!(
        scratch.absent(binding),
        &[Presence::Absent, Presence::Present],
        "absent mask must mark only the demanded dead crossing input"
    );
}
