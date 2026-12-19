//! Tests for `WitnessRunService`, witness domain/need evaluation, lazy fact index, and exact certificates.
use super::constants::{
    SOFT_CAP_ACTIVE_BINDINGS, SOFT_CAP_DISTINCT_SEEN_WORDS, SOFT_CAP_DISTINCT_UNIQUE,
    SOFT_CAP_LITERAL_HEADS, SOFT_CAP_LITERAL_PREVIOUS,
};
use super::interface::WitnessRunServicePort;
use super::service::{WitnessRunService, WitnessSessionWriter};
use super::types::RemainingWords;
use super::types::{
    BitHit, BitWord, DomainMemoAnswer, DomainPrecision, NeedMemoAnswer, WitnessBitMask,
    WitnessEvalState,
};
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::ClauseTable;
use crate::screen::concepts::compact::interface::CompactServicePort as _;
use crate::screen::concepts::compile::constants::NEED_EMPTY;
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, CrossingDomainRoot, DomainId, ExactEligibility, FactAvailability,
    FactColumnFilter, FactSlot, NeedId, RootCertificate, RootIndex, ScreenDomain, ScreenNeed,
    WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::probe::interface::{ProbeServicePort, ProbeSessionServicePort};
use crate::screen::concepts::witness_run::interface::WitnessRunSessionServicePort as _;
use crate::screen::concepts::word_patterns::types::PatternText;
use crate::screen::concepts::{fact_words, probe};
use crate::screen::interface::ScreenCleanupServicePort as _;
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::service_test as screening;
use crate::screen::service_test::RecordingKit;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, Occupancy, ParseRecovery, PositionWords, ProjectionCoverage,
    RowsKnown, ScreenScratch, ScreenWord, Screens, Verdict,
};
use crate::screen::types::{LocatedNodesIter, NodeSet, ScreenResults, ScreenText};
use core::iter::Empty;
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, Offset, Position, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{FieldCode, FileColumns, KindBits, KindsPresent, Presence};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
struct EmptyReader;
#[derive(Clone, Copy)]
struct EmptyCursor;
impl ColumnRead for EmptyCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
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

struct MockWitnessFile<T> {
    tree: T,
    parse: ParseRecovery,
    words: Option<Vec<TextId>>,
    partials: Vec<Relation>,
    fact_rows_unknown: bool,
    domain_demand: DomainDemand,
}

impl<T: TreeReadServicePort> ScreenFileServicePort for MockWitnessFile<T> {
    type Reader<'r> = EmptyReader;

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
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&self.partials)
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
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::<Empty<ScreenWord<'_>>>::Unknown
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
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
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

struct FactFile<T> {
    tree: T,
    keys: Vec<u64>,
    vals: Vec<u64>,
    fact_calls: AtomicUsize,
    complete: Completeness,
    words: Option<Vec<TextId>>,
    unknown_facts: bool,
}

impl<T: TreeReadServicePort> ScreenFileServicePort for FactFile<T> {
    type Reader<'r> = PairReader<'r>;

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
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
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
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::<Empty<ScreenWord<'_>>>::Unknown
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

fn tree_with_kind(kind: u16) -> impl TreeReadServicePort {
    let mut tree = wiring::trees(Off).empty();
    let writer = tree.writer(Count::from(8_usize));
    writer.enter_node(
        KindBits::from(kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _done = writer.finished();
    tree
}

fn fixture_screens() -> Screens {
    let rel = wiring::relations(Off).all().first().copied();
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
            crate::screen::concepts::exact::types::ExactOutputColumn::Location(
                LocationColumn::File,
            ),
            crate::screen::concepts::exact::types::ExactOutputColumn::Location(
                LocationColumn::Span,
            ),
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
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    }
}

#[test]
fn checks_preserves_skip_handles_unknown_facts_and_certifies_exact_candidate() {
    check(&super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    ));
    let kit = RecordingKit::default();
    check(&super::factory::new(
        probe::factory::new(kit.clone()),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), kit.clone()),
            kit.clone(),
        ),
        kit,
    ));
}

/// Recorded and unrecorded passes must produce the same verdicts and certified node positions.
fn check(service: &impl WitnessRunServicePort) {
    let screens = fixture_screens();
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
    let expected = [Verdict::Skip, Verdict::Run, Verdict::ExactCandidate];
    assert_ne!(verdicts, expected);
    with_witness_run(service, &whole_file, &mut scratch).checks(&screens, &bindings, &mut verdicts);
    assert_eq!(
        verdicts, expected,
        "checks must keep Skip, never skip Facts::Unknown, and certify ExactCandidate"
    );
    let located: Vec<_> =
        LocatedNodesIter::from((&scratch, &screens, BindingNumber(Count::from(2_usize)))).collect();
    assert_eq!(
        located.first().map(|item| Occupancy::from(&item.nodes)),
        Some(Occupancy::Occupied),
        "proved NodeSet must be Occupied"
    );
    assert_eq!(
        located
            .first()
            .map(|item| item.nodes.into_iter().collect::<Vec<_>>()),
        Some(vec![Position::from(0_u32)]),
        "NodeSet must yield node position 0"
    );
}

#[test]
fn recovered_parse_suppresses_witnesses_and_charges_zero_distinct_pairs() {
    let screens = fixture_screens();
    let service = super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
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
    with_witness_run(&service, &recovered_file, &mut scratch).checks(
        &screens,
        &bindings,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Skip, Verdict::Run, Verdict::Run],
        "recovered parse must suppress witness checks and keep existing Skip"
    );
    assert_eq!(
        ScreenResults::from(&scratch).distinct_pairs,
        Count::from(0_usize),
        "recovered parse must charge zero distinct_pairs"
    );
}

#[test]
fn recovered_parse_deferred_excluded_binding_returns_run_never_skip() {
    let screens = fixture_screens();
    let service = super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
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
    with_witness_run(&service, &recovered_file, &mut scratch).checks(
        &screens,
        &[binding],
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
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let service = super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    let mut scratch = ScreenScratch::default();

    let unneeded = MockWitnessFile {
        tree: wiring::trees(Off).empty(),
        parse: ParseRecovery::Whole,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };
    let mut verdicts = [Verdict::Run];
    with_witness_run(&service, &unneeded, &mut scratch).checks(&screens, &[binding], &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "declined or undemanded projection domain must leave dead-origin bit clear"
    );

    let needed = MockWitnessFile {
        tree: wiring::trees(Off).empty(),
        parse: ParseRecovery::Whole,
        words: None,
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Needed,
    };
    with_witness_run(&service, &needed, &mut scratch).checks(&screens, &[binding], &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Absent],
        "demanded dead origin with one surviving crossing must yield Absent"
    );
    assert_eq!(
        &scratch[binding],
        &[Presence::Absent, Presence::Present],
        "absent mask must mark only the demanded dead crossing input"
    );
}

#[test]
fn lazy_fact_index_builds_once_per_file_and_rebuilds_on_file_reset() {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    if let Some(&rel) = wiring::relations(Off).all().first() {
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
        tree: wiring::trees(Off).empty(),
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
    let mut scratch = ScreenScratch::default();
    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );

    let words = fact_words::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        Off,
    );
    let service = WitnessRunService::new(probe::factory::new(Off), words, Off);
    let first =
        WitnessSessionWriter::from((&service, &file, &mut scratch)).eval_domain(&program, filter_a);
    let located_four = match &first {
        DomainMemoAnswer::Nodes { mask, .. } => {
            BitHit::from((mask, Position::from(4_u32))) == BitHit::Present
        }
        DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending => false,
    };
    assert!(located_four, "first filter must locate node 4");
    let second =
        WitnessSessionWriter::from((&service, &file, &mut scratch)).memoized_need(&program, need_b);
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

    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let _after_reset =
        WitnessSessionWriter::from((&service, &file, &mut scratch)).eval_domain(&program, filter_a);
    assert_eq!(
        file.fact_calls.load(Ordering::SeqCst),
        2_usize,
        "resetting for the next file must rebuild the lazy index"
    );
}

fn build_coverage_and_unknown_program() -> (WitnessProgram, DomainId, DomainId, DomainId, NeedId) {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    if let Some(&rel) = wiring::relations(Off).all().first() {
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
        tree: wiring::trees(Off).empty(),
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
    let mut scratch = ScreenScratch::default();
    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let service = WitnessRunService::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    assert!(
        matches!(
            WitnessSessionWriter::from((&service, &partial_words_file, &mut scratch))
                .eval_domain(&program, text_dom),
            DomainMemoAnswer::Unconstrained
        ),
        "partial word coverage must yield Unconstrained"
    );
    assert!(
        matches!(
            WitnessSessionWriter::from((&service, &partial_words_file, &mut scratch))
                .eval_domain(&program, kind_dom),
            DomainMemoAnswer::Unconstrained
        ),
        "partial kind coverage must yield Unconstrained"
    );
    assert_eq!(
        WitnessSessionWriter::from((&service, &partial_words_file, &mut scratch))
            .memoized_need(&program, text_need),
        NeedMemoAnswer::MayHold,
        "partial word coverage must never prove Empty"
    );
}

#[test]
fn unknown_fact_downgrades_both_precision_to_approximate() {
    let (program, _, _, both_dom, _) = build_coverage_and_unknown_program();
    let mut tree = wiring::trees(Off).empty();
    {
        let writer = tree.writer(Count::from(4_usize));
        writer.enter_node(
            KindBits::from(1_u16),
            FieldCode::from(0_u16),
            Offset::from(0_u32),
        );
        writer.leave_node(Offset::from(4_u32));
        let _done = writer.finished();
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
    let mut scratch = ScreenScratch::default();
    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let service = WitnessRunService::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    assert!(
        matches!(
            WitnessSessionWriter::from((&service, &unknown_fact_file, &mut scratch))
                .eval_domain(&program, both_dom),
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

    let selected = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(both_dom));
    program.roots.push(selected);
    crate::screen::concepts::compact::factory::new(Off).compact(&mut program, &[]);
    let root = program.roots.last().expect("selected witness").0;
    let Some(ScreenNeed::Some(compacted_domain)) = program.needs.get(root) else {
        panic!("compacted domain witness")
    };
    assert_eq!(program.syntax_only.len(), program.domains.len());
    let mut tree = wiring::trees(Off).empty();
    let writer = tree.writer(Count::from(4_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.leave_node(Offset::from(4_u32));
    let _done = writer.finished();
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
    let mut scratch = ScreenScratch::default();
    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let service = WitnessRunService::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    let answer = WitnessSessionWriter::from((&service, &file, &mut scratch))
        .eval_domain(&program, *compacted_domain);
    assert!(
        matches!(answer, DomainMemoAnswer::Nodes { mask, .. } if BitHit::from(&mask) == BitHit::Absent)
    );
    assert_eq!(file.fact_calls.load(Ordering::Relaxed), 0_usize);
}

#[test]
fn end_file_and_shrink_releases_oversized_witness_buffers() {
    let mut eval = WitnessEvalState::default();
    let words: Vec<TextId> = (0_u32..20_000_u32).map(TextId::from).collect();
    let _mask =
        WitnessBitMask::positions_of(&mut eval.literal_positions, TextId::from(42_u32), &words);
    let _count = RemainingWords {
        scan: &mut eval.distinct_words,
        column: &words,
    }
    .count();
    eval.active_bindings
        .resize(SOFT_CAP_ACTIVE_BINDINGS * 4_usize, Count::from(0_usize));
    eval.fact_words
        .seen
        .resize(SOFT_CAP_DISTINCT_SEEN_WORDS * 4_usize, BitWord(0_u64));
    let mut big_mask = WitnessBitMask::default();
    big_mask.extend([Position::from(100_000_u32)]);
    eval.domain_answers.push(DomainMemoAnswer::exact(big_mask));

    let mut buffers = ScreenScratch {
        eval,
        ..ScreenScratch::default()
    };
    screening::cleanup(&screening::new_screen_service(), &mut buffers).end_file_and_shrink();
    let mut released = buffers.eval;

    assert!(released.literal_positions.heads.capacity() <= SOFT_CAP_LITERAL_HEADS * 2_usize);
    assert!(released.literal_positions.previous.capacity() <= SOFT_CAP_LITERAL_PREVIOUS);
    assert!(released.distinct_words.unique.capacity() <= SOFT_CAP_DISTINCT_UNIQUE);
    assert!(released.distinct_words.seen.capacity() <= SOFT_CAP_DISTINCT_SEEN_WORDS);
    assert!(released.fact_words.seen.capacity() <= SOFT_CAP_DISTINCT_SEEN_WORDS);
    assert!(released.active_bindings.capacity() <= SOFT_CAP_ACTIVE_BINDINGS);
    assert!(released.domain_answers.is_empty());

    released.start_test_file(
        Count::from(2_usize),
        Count::from(4_usize),
        Count::from(1_usize),
    );
    let small_words = [TextId::from(7_u32), TextId::from(9_u32)];
    let hit = WitnessBitMask::positions_of(
        &mut released.literal_positions,
        TextId::from(9_u32),
        &small_words,
    );
    assert_eq!(BitHit::from((&hit, Position::from(1_u32))), BitHit::Present);
}

#[test]
fn literal_pos_index_skips_zero_sentinel_entries() {
    let mut eval = WitnessEvalState::default();
    let zero = TextId::from(0_u32);
    let target = TextId::from(7_u32);
    let words = [zero, zero, target, zero, target, zero];
    let mask = WitnessBitMask::positions_of(&mut eval.literal_positions, target, &words);
    assert_eq!(
        BitHit::from((&mask, Position::from(2_u32))),
        BitHit::Present
    );
    assert_eq!(
        BitHit::from((&mask, Position::from(4_u32))),
        BitHit::Present
    );
    assert_eq!(
        Count::from(NodeSet::from_words(&mask.words).into_iter().count()),
        Count::from(2_usize)
    );
    assert!(
        !eval.literal_positions.heads.contains_key(&zero),
        "TextId(0) internal AST nodes must never be inserted into LiteralPosIndex::heads"
    );
}

/// An admission policy that excludes a selected binding before the production guard runs.
struct ExcludingGuard<G> {
    excluded: BindingNumber,
    rest: G,
}

impl<G: ProbeServicePort> ProbeServicePort for ExcludingGuard<G> {
    type Recorder = G::Recorder;
    fn instruments(&self) -> &G::Recorder {
        self.rest.instruments()
    }
    type Session<'a, F>
        = ExcludingGuard<G::Session<'a, F>>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}
impl<'a, G: ProbeServicePort, F: ScreenFileServicePort>
    From<(&'a ExcludingGuard<G>, &'a F, &'a mut ScreenScratch)>
    for ExcludingGuard<G::Session<'a, F>>
{
    fn from((owner, file, buffers): (&'a ExcludingGuard<G>, &'a F, &'a mut ScreenScratch)) -> Self {
        Self {
            excluded: owner.excluded,
            rest: G::Session::from((&owner.rest, file, buffers)),
        }
    }
}
impl<G: ProbeSessionServicePort> ProbeSessionServicePort for ExcludingGuard<G> {
    fn resolve(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count {
        for (binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
            if *binding == self.excluded {
                *verdict = Verdict::Skip;
            }
        }
        self.rest.resolve(screens, bindings, verdicts)
    }
}
#[test]
fn selected_guard_can_exclude_an_otherwise_certified_binding() {
    let selected = BindingNumber(Count::from(2_usize));
    let file = MockWitnessFile {
        tree: tree_with_kind(5_u16),
        parse: ParseRecovery::Whole,
        words: Some(vec![TextId::from(1_u32)]),
        partials: Vec::new(),
        fact_rows_unknown: true,
        domain_demand: DomainDemand::Unneeded,
    };
    let screens = fixture_screens();
    let mut scratch = ScreenScratch::default();
    let ordinary = super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    let mut actual = [Verdict::Run];
    with_witness_run(&ordinary, &file, &mut scratch).checks(&screens, &[selected], &mut actual);
    assert_eq!(actual, [Verdict::ExactCandidate]);
    let modified = super::factory::new(
        ExcludingGuard {
            excluded: selected,
            rest: probe::factory::new(Off),
        },
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    let mut adjusted = [Verdict::Run];
    with_witness_run(&modified, &file, &mut scratch).checks(&screens, &[selected], &mut adjusted);
    assert_eq!(adjusted, [Verdict::Skip]);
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

/// Builds the 4-node tree `0(kind=1,0..10) -> 1(kind=2,1..9) -> 2(kind=2,2..8) -> 3(kind=3,2..8)`.
fn nested_same_span_tree() -> impl TreeReadServicePort {
    let mut tree = wiring::trees(Off).empty();
    let writer = tree.writer(Count::from(16_usize));
    writer.enter_node(
        KindBits::from(1_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    writer.enter_node(
        KindBits::from(2_u16),
        FieldCode::from(0_u16),
        Offset::from(1_u32),
    );
    writer.enter_node(
        KindBits::from(2_u16),
        FieldCode::from(0_u16),
        Offset::from(2_u32),
    );
    writer.enter_node(
        KindBits::from(3_u16),
        FieldCode::from(0_u16),
        Offset::from(2_u32),
    );
    writer.leave_node(Offset::from(8_u32));
    writer.leave_node(Offset::from(8_u32));
    writer.leave_node(Offset::from(9_u32));
    writer.leave_node(Offset::from(10_u32));
    let _done = writer.finished();
    tree
}

#[test]
fn transitive_edge_and_same_span_domains_evaluate_accurately() {
    let file = MockWitnessFile {
        tree: nested_same_span_tree(),
        parse: ParseRecovery::Whole,
        words: Some(vec![TextId::from(1_u32); 4_usize]),
        partials: Vec::new(),
        fact_rows_unknown: false,
        domain_demand: DomainDemand::Unneeded,
    };

    let mut program = WitnessProgram::empty();
    let kind2 = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let kind3 = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(3_u16)));
    let desc_kind2 = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Descendants(kind2));
    let nested_kind2 = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: kind2,
        right: desc_kind2,
    });
    let same_span_kind3 = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::SameSpan(kind3));
    let kind2_with_kind3_span = DomainId(program.domains.len());
    program.domains.push(ScreenDomain::Both {
        left: kind2,
        right: same_span_kind3,
    });
    let need_nested = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(nested_kind2));
    let need_span = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind2_with_kind3_span));
    program.roots.extend([need_nested, need_span]);
    crate::screen::concepts::compact::factory::new(Off).compact(&mut program, &[]);

    let runner = super::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        Off,
    );
    let mut scratch = ScreenScratch::default();
    scratch.eval.start_test_file(
        Count::from(program.needs.len()),
        Count::from(program.domains.len()),
        Count::from(program.facts.len()),
    );
    let Some(&ScreenNeed::Some(compacted_nested)) = program
        .roots
        .first()
        .and_then(|root| program.needs.get(root.0))
    else {
        panic!("nested root must be Some");
    };
    let nested_ans = WitnessSessionWriter::with(&runner, &file, &mut scratch)
        .eval_domain(&program, compacted_nested);
    let DomainMemoAnswer::Nodes {
        mask: nested_mask, ..
    } = nested_ans
    else {
        panic!("expected exact nodes mask for nested kind2");
    };
    let nested_positions: Vec<u32> = NodeSet::from_words(&nested_mask.words)
        .into_iter()
        .map(u32::from)
        .collect();
    assert_eq!(
        nested_positions,
        vec![2_u32],
        "transitive Descendants(kind2) & kind2 must retain node 2 (strict descendant of node 1)"
    );

    let Some(&ScreenNeed::Some(compacted_span)) = program
        .roots
        .get(1_usize)
        .and_then(|root| program.needs.get(root.0))
    else {
        panic!("same-span root must be Some");
    };
    let span_ans = WitnessSessionWriter::with(&runner, &file, &mut scratch)
        .eval_domain(&program, compacted_span);
    let DomainMemoAnswer::Nodes {
        mask: span_mask, ..
    } = span_ans
    else {
        panic!("expected exact nodes mask for SameSpan intersection");
    };
    let span_positions: Vec<u32> = NodeSet::from_words(&span_mask.words)
        .into_iter()
        .map(u32::from)
        .collect();
    assert_eq!(
        span_positions,
        vec![2_u32],
        "kind2 & SameSpan(kind3) must retain only node 2 sharing byte span 2..8 with node 3"
    );
}
