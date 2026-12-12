//! Tests for `WitnessRunService`, witness domain/need evaluation, lazy fact index, and exact certificates.

use super::interface::WitnessRun as _;
use super::service::{WitnessRunService, eval_domain, eval_need};
use super::types::{BitHit, DomainMemoAnswer, DomainPrecision, NeedMemoAnswer, WitnessEvalState};
use crate::screen::concepts::clauses::types::ClauseTable;
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, CrossingDomainRoot, DomainId, ExactEligibility, FactAvailability,
    FactColumnFilter, FactSlot, NEED_EMPTY, NeedId, RootCertificate, RootIndex, ScreenDomain,
    ScreenNeed, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::types::{ExactOutputColumn, LocationColumn};
use crate::screen::concepts::patterns::types::PatternText;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, Occupancy, ParseRecovery, PositionWords, ProjectionCoverage,
    RowsKnown, ScreenScratch, ScreenWord, Screens, Verdict, WordMatch, WordScan,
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
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
struct EmptyReader;
#[derive(Clone, Copy)]
struct EmptyCursor;
impl ColumnRead for EmptyCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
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
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]> {
        std::borrow::Cow::Borrowed(&self.partials)
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        if self.fact_rows_unknown {
            RowsKnown::Unknown
        } else {
            RowsKnown::NoRows
        }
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

#[derive(Clone, Copy)]
struct PairReader<'a> {
    keys: &'a [u64],
    vals: &'a [u64],
}

#[derive(Clone, Copy)]
struct SliceCursor<'a>(&'a [u64]);

impl ColumnRead for SliceCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        CellWord::from(self.0.get(idx).copied().unwrap_or(0_u64))
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}

impl StoredRead for PairReader<'_> {
    fn width(&self) -> Count {
        Count::from(2_usize)
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        if u32::from(column) == 0_u32 {
            CellKind::Node
        } else {
            CellKind::Symbol
        }
    }
    fn rows(&self) -> RowCount {
        RowCount::from(self.keys.len())
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
}

impl TableColumns for PairReader<'_> {
    type Cursor<'c>
        = SliceCursor<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        if u32::from(column) == 0_u32 {
            SliceCursor(self.keys)
        } else {
            SliceCursor(self.vals)
        }
    }
}

struct FactFile {
    tree: FileTree,
    keys: Vec<u64>,
    vals: Vec<u64>,
    fact_calls: AtomicUsize,
    complete: Completeness,
    words: Option<Vec<TextId>>,
    unknown_facts: bool,
}

impl ScreenFile for FactFile {
    type Tree = FileTree;
    type Reader<'r> = PairReader<'r>;

    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(b"".as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/demo.ext")
    }
    fn parse(&self) -> ParseRecovery {
        ParseRecovery::Whole
    }
    fn words(&self) -> PositionWords<'_> {
        match &self.words {
            Some(ids) => PositionWords::Projected(ids),
            None => PositionWords::NotProjected,
        }
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]> {
        std::borrow::Cow::Borrowed(&[])
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        if self.unknown_facts {
            RowsKnown::Unknown
        } else if self.keys.is_empty() {
            RowsKnown::NoRows
        } else {
            RowsKnown::Rows
        }
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        let _prev = self.fact_calls.fetch_add(1_usize, Ordering::SeqCst);
        if self.unknown_facts {
            return Facts::Unknown;
        }
        Facts::Rows(PairReader {
            keys: &self.keys,
            vals: &self.vals,
        })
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
        DomainDemand::Unneeded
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
    let state = &mut program;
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
        columns: vec![
            ExactOutputColumn::Location(LocationColumn::File),
            ExactOutputColumn::Location(LocationColumn::Span),
        ]
        .into_boxed_slice(),
        location_columns: Some(vec![LocationColumn::File, LocationColumn::Span].into_boxed_slice()),
        distinct: Presence::Absent,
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
    Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    }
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
fn recovered_parse_deferred_excluded_binding_returns_run_never_skip() {
    let screens = fixture_screens();
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let binding = BindingNumber(Count::from(1_usize));
    let _inserted = scratch.clauses.deferred_excluded.insert(binding);
    let recovered_file = MockWitnessFile {
        tree: tree_with_kind(5_u16),
        parse: ParseRecovery::Recovered,
        words: Some(vec![TextId::from(1_u32)]),
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Run];
    service.checks(
        &screens,
        &[binding],
        &recovered_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "deferred-excluded binding on a recovered parse must resolve to Verdict::Run, never Skip"
    );
}

#[test]
fn cut_binding_respects_projection_domain_demand_for_absent_verdict() {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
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
    let screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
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

#[test]
fn lazy_fact_index_builds_once_per_file_and_rebuilds_on_file_reset() {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    if let Some(&rel) = CatalogService.all().first() {
        state.facts.push(WitnessFact {
            relation: rel,
            family: WitnessFamily::Fact,
            key_column: Some(ColumnNumber::from(0_u32)),
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Eligible,
        });
    }
    let filter_a = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: Some(FactColumnFilter {
            column: ColumnNumber::from(1_u32),
            literals: vec![TextId::from(10_u32)].into_boxed_slice(),
        }),
    });
    let filter_b = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: Some(FactColumnFilter {
            column: ColumnNumber::from(1_u32),
            literals: vec![TextId::from(20_u32)].into_boxed_slice(),
        }),
    });
    let need_b = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(filter_b));

    let file = FactFile {
        tree: FileTree::default(),
        keys: vec![4_u64, 9_u64],
        vals: vec![10_u64, 99_u64],
        fact_calls: AtomicUsize::new(0_usize),
        complete: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        words: None,
        unknown_facts: false,
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );

    let first = eval_domain(&program, filter_a, &file, &mut eval);
    let located_four = match &first {
        DomainMemoAnswer::Nodes { mask, .. } => {
            mask.contains_position(Position::from(4_u32)) == BitHit::Present
        }
        DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending => false,
    };
    assert!(located_four, "first filter must locate node 4");
    let second = eval_need(&program, need_b, &file, &mut eval);
    assert_eq!(
        second,
        NeedMemoAnswer::Empty,
        "second filter for absent literal 20 must report Empty"
    );
    assert_eq!(
        file.fact_calls.load(Ordering::SeqCst),
        1_usize,
        "two filters on the same relation/column must build the lazy index only once per file"
    );

    eval.reset_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let _after_reset = eval_domain(&program, filter_a, &file, &mut eval);
    assert_eq!(
        file.fact_calls.load(Ordering::SeqCst),
        2_usize,
        "resetting for the next file must rebuild the lazy index"
    );
}

fn build_coverage_and_unknown_program() -> (WitnessProgram, DomainId, DomainId, DomainId, NeedId) {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    if let Some(&rel) = CatalogService.all().first() {
        state.facts.push(WitnessFact {
            relation: rel,
            family: WitnessFamily::Fact,
            key_column: Some(ColumnNumber::from(0_u32)),
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Eligible,
        });
    }
    let text_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Text(PatternText(Box::from("missing_word"))));
    let text_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(text_dom));
    let kind_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let fact_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let both_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Both {
        left: kind_dom,
        right: fact_dom,
    });
    (program, text_dom, kind_dom, both_dom, text_need)
}

#[test]
fn partial_projection_coverage_returns_unconstrained_and_may_hold() {
    let (program, text_dom, kind_dom, _, text_need) = build_coverage_and_unknown_program();
    let partial_words_file = FactFile {
        tree: FileTree::default(),
        keys: Vec::new(),
        vals: Vec::new(),
        fact_calls: AtomicUsize::new(0_usize),
        complete: Completeness {
            kinds: ProjectionCoverage::Partial,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Partial,
        },
        words: Some(Vec::new()),
        unknown_facts: false,
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    assert!(
        matches!(
            eval_domain(&program, text_dom, &partial_words_file, &mut eval),
            DomainMemoAnswer::Unconstrained
        ),
        "partial word coverage must yield Unconstrained"
    );
    assert!(
        matches!(
            eval_domain(&program, kind_dom, &partial_words_file, &mut eval),
            DomainMemoAnswer::Unconstrained
        ),
        "partial kind coverage must yield Unconstrained"
    );
    assert_eq!(
        eval_need(&program, text_need, &partial_words_file, &mut eval),
        NeedMemoAnswer::MayHold,
        "partial word coverage must never prove Empty"
    );
}

#[test]
fn unknown_fact_downgrades_both_precision_to_approximate() {
    let (program, _, _, both_dom, _) = build_coverage_and_unknown_program();
    let mut tree = FileTree::default();
    {
        let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
        writer.enter_node(
            KindBits::from(1_u16),
            FieldCode::from(0_u16),
            Offset::from(0_u32),
        );
        writer.leave_node(Offset::from(4_u32));
        let _done = ryo_tree::tree_write::service::finished(&mut writer);
    }
    let unknown_fact_file = FactFile {
        tree,
        keys: Vec::new(),
        vals: Vec::new(),
        fact_calls: AtomicUsize::new(0_usize),
        complete: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        words: Some(vec![TextId::from(1_u32)]),
        unknown_facts: true,
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    assert!(
        matches!(
            eval_domain(&program, both_dom, &unknown_fact_file, &mut eval),
            DomainMemoAnswer::Nodes {
                precision: DomainPrecision::Approximate,
                ..
            }
        ),
        "Unknown fact in Both must downgrade precision to Approximate so exact certification falls back to Run"
    );
}

#[test]
fn both_domain_evaluates_syntax_before_facts_and_skips_fill_when_empty() {
    let (mut program, _, _, _, _) = build_coverage_and_unknown_program();
    let absent_kind = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(99_u16)));
    let fact_dom = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let both_dom = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: fact_dom,
        right: absent_kind,
    });
    program.syntax_only =
        crate::screen::concepts::compact::service::compute_syntax_only(&program.domains);
    program.edges = vec![None; program.domains.len()];
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    let file = FactFile {
        tree,
        keys: vec![0_u64],
        vals: vec![1_u64],
        fact_calls: AtomicUsize::new(0_usize),
        complete: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        words: Some(vec![TextId::from(1_u32)]),
        unknown_facts: false,
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let answer = eval_domain(&program, both_dom, &file, &mut eval);
    assert!(
        matches!(answer, DomainMemoAnswer::Nodes { mask, .. } if mask.has_any() == BitHit::Absent)
    );
    assert_eq!(file.fact_calls.load(Ordering::Relaxed), 0_usize);
}

#[test]
fn end_file_and_shrink_releases_oversized_witness_buffers() {
    use super::constants::{
        SOFT_CAP_ACTIVE_BINDINGS, SOFT_CAP_DISTINCT_SEEN_WORDS, SOFT_CAP_DISTINCT_UNIQUE,
        SOFT_CAP_LITERAL_HEADS, SOFT_CAP_LITERAL_PREVIOUS,
    };
    use super::types::WitnessBitMask;

    let mut eval = WitnessEvalState::default();
    let words: Vec<TextId> = (0_u32..20_000_u32).map(TextId::from).collect();
    let _mask = eval
        .literal_positions
        .positions_of(TextId::from(42_u32), &words);
    while eval.distinct_words.next_distinct(&words).is_some() {}
    eval.active_bindings
        .resize(SOFT_CAP_ACTIVE_BINDINGS * 4_usize, Count::from(0_usize));
    let mut big_mask = WitnessBitMask::default();
    big_mask.insert_position(Position::from(100_000_u32));
    eval.domain_answers.push(DomainMemoAnswer::exact(big_mask));

    eval.end_file_and_shrink();

    assert!(eval.literal_positions.heads.capacity() <= SOFT_CAP_LITERAL_HEADS * 2_usize);
    assert!(eval.literal_positions.previous.capacity() <= SOFT_CAP_LITERAL_PREVIOUS);
    assert!(eval.distinct_words.unique.capacity() <= SOFT_CAP_DISTINCT_UNIQUE);
    assert!(eval.distinct_words.seen.capacity() <= SOFT_CAP_DISTINCT_SEEN_WORDS);
    assert!(eval.active_bindings.capacity() <= SOFT_CAP_ACTIVE_BINDINGS);
    assert!(eval.domain_answers.is_empty());

    eval.reset_file(
        Count::from(2_usize),
        Count::from(4_usize),
        Count::from(1_usize),
    );
    let small_words = [TextId::from(7_u32), TextId::from(9_u32)];
    let hit = eval
        .literal_positions
        .positions_of(TextId::from(9_u32), &small_words);
    assert_eq!(
        hit.contains_position(Position::from(1_u32)),
        BitHit::Present
    );
}

#[test]
fn literal_pos_index_skips_zero_sentinel_entries() {
    let mut eval = WitnessEvalState::default();
    let zero = TextId::from(0_u32);
    let target = TextId::from(7_u32);
    let words = [zero, zero, target, zero, target, zero];
    let mask = eval.literal_positions.positions_of(target, &words);
    assert_eq!(
        mask.contains_position(Position::from(2_u32)),
        BitHit::Present
    );
    assert_eq!(
        mask.contains_position(Position::from(4_u32)),
        BitHit::Present
    );
    assert_eq!(mask.popcount(), Count::from(2_usize));
    assert!(
        !eval.literal_positions.heads.contains_key(&zero),
        "TextId(0) internal AST nodes must never be inserted into LiteralPosIndex::heads"
    );
}

#[test]
fn two_phase_checks_resolves_syntax_empty_bindings_without_probing_facts() {
    let mut program = WitnessProgram::empty();
    let rel = *CatalogService
        .all()
        .first()
        .expect("catalog has at least one relation");
    program.facts.push(WitnessFact {
        relation: rel,
        family: WitnessFamily::Fact,
        key_column: Some(ColumnNumber::from(0_u32)),
        available: FactAvailability::Available,
        absent: Presence::Present,
        exact: ExactEligibility::Eligible,
    });
    let fact_dom = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let present_kind = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let absent_kind = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(99_u16)));
    // Nested Both(Both(Kind(present), Fact), Both(Kind(absent), Fact)) — neither immediate child is
    // syntax-only, so only the compile-time monotone syntax upper bound proves it empty without
    // touching facts!
    let left_mix = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: present_kind,
        right: fact_dom,
    });
    let right_mix = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: absent_kind,
        right: fact_dom,
    });
    let nested = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: left_mix,
        right: right_mix,
    });
    let root_need = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(nested));
    let root_idx = RootIndex(program.roots.len());
    program.roots.push(root_need);

    let binding = BindingNumber(Count::from(0_usize));
    let _old = program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: Box::new([root_idx]),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let need_costs = vec![Count::from(1_usize); program.needs.len()];
    crate::screen::concepts::compact::service::compact_and_optimize(&mut program, &need_costs);

    let screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let file = FactFile {
        tree,
        keys: vec![0_u64],
        vals: vec![1_u64],
        fact_calls: AtomicUsize::new(0_usize),
        complete: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        words: Some(vec![TextId::from(1_u32)]),
        unknown_facts: false,
    };
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(verdicts, [Verdict::Skip]);
    assert_eq!(
        file.fact_calls.load(Ordering::Relaxed),
        0_usize,
        "syntax-only upper bound must reject nested mixed domain without probing facts"
    );
}

#[test]
fn deferred_excluded_split_binding_populates_absent_mask_and_runs_on_recovered() {
    let mut program = WitnessProgram::empty();
    let root_idx = RootIndex(program.roots.len());
    program.roots.push(NeedId(0_usize));
    let binding = BindingNumber(Count::from(5_usize));
    let _old = program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(5_u32),
            roots: Box::new([root_idx, root_idx]),
            crossing_count: Count::from(2_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let service = WitnessRunService::new(Off);

    // Whole parse: deferred-excluded split binding resolves to DeferredEmpty with full Absent mask.
    let mut scratch = ScreenScratch::default();
    let _inserted = scratch.clauses.deferred_excluded.insert(binding);
    let whole_file = MockWitnessFile {
        tree: FileTree::default(),
        parse: ParseRecovery::Whole,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Run];
    service.checks(
        &screens,
        &[binding],
        &whole_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(verdicts, [Verdict::DeferredEmpty]);
    assert_eq!(
        scratch.absent(binding),
        &[Presence::Absent, Presence::Absent],
        "deferred-excluded split binding must populate absent mask for every crossing"
    );

    // Recovered parse: split binding must fall back to Run, never DeferredEmpty.
    let mut rec_scratch = ScreenScratch::default();
    let _inserted_rec = rec_scratch.clauses.deferred_excluded.insert(binding);
    let rec_file = MockWitnessFile {
        tree: FileTree::default(),
        parse: ParseRecovery::Recovered,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut rec_verdicts = [Verdict::Run];
    service.checks(
        &screens,
        &[binding],
        &rec_file,
        &mut rec_scratch,
        &mut rec_verdicts,
    );
    assert_eq!(rec_verdicts, [Verdict::Run]);
}

#[test]
fn embedded_tree_declines_exact_certification() {
    let mut program = WitnessProgram::empty();
    let kind_dom = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let root_need = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_dom));
    let root_idx = RootIndex(program.roots.len());
    program.roots.push(root_need);
    program.exact.push(RootCertificate {
        root: root_idx,
        nodes: kind_dom,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: Box::new([
            ExactOutputColumn::Location(LocationColumn::File),
            ExactOutputColumn::Location(LocationColumn::Span),
        ]),
        location_columns: Some(Box::new([LocationColumn::File, LocationColumn::Span])),
        distinct: Presence::Absent,
    });
    let binding = BindingNumber(Count::from(0_usize));
    let _old = program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: Box::new([root_idx]),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let need_costs = vec![Count::from(1_usize); program.needs.len()];
    crate::screen::concepts::compact::service::compact_and_optimize(&mut program, &need_costs);

    let screens = Screens {
        program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(8_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _root = writer.embed(
        0_u32.into(),
        ryo_tree::EmbeddedText {
            text: "x".into(),
            mapping: ryo_tree::EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(4_u32),
    );
    writer.leave_node(Offset::from(8_u32));
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let file = MockWitnessFile {
        tree,
        parse: ParseRecovery::Whole,
        words: Some(vec![TextId::from(1_u32), TextId::from(1_u32)]),
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let service = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.checks(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "embedded tree (own_end < element_count) must decline ExactCandidate certification"
    );
}
