//! Unit tests for per-file distinct fact-word caching in `eval_fact_column_need`.

use crate::scan::service_test as wiring;
use crate::screen::concepts::fact_words::interface::{
    FactWordsServicePort, FactWordsSessionServicePort as _,
};
use crate::screen::concepts::probe::types::CompiledWordMatcher;
use crate::screen::concepts::witness_run::constants::UNSUPPORTED_SCOPE;
use crate::screen::concepts::witness_run::types::{PreparedTagProbe, TagSlotTable};
use crate::screen::concepts::word_patterns::types::PatternMatch;

use crate::screen::concepts::compile::types::{
    ExactEligibility, FactAvailability, FactSlot, PatternSlot, Polarity, ScopeTag, WitnessFact,
    WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::probe::types::PatternCheck;
use crate::screen::concepts::witness_run::types::{NeedMemoAnswer, WitnessEvalState};
use crate::screen::concepts::word_patterns::types::{
    CompiledMatcher, CompiledOutcome, CompiledPattern,
};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::ScreenText;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenWord,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::types::Function;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
struct EmptyReader;
#[derive(Clone, Copy)]
struct EmptyCol;

impl ColumnRead for EmptyCol {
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
    type Cursor<'c> = EmptyCol;

    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        EmptyCol
    }
}

struct CountingWordFile<T> {
    tree: T,
    words: Vec<u32>,
    texts: Vec<&'static [u8]>,
    emit_raw_text: Presence,
    any_word_calls: Cell<usize>,
    test_text_calls: Cell<usize>,
}

impl<T: TreeReadServicePort> ScreenFileServicePort for CountingWordFile<T> {
    type Reader<'r> = EmptyReader;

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
        SourcePath::from("counting.py")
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
        RowsKnown::Rows
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        Facts::Unknown
    }
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        self.any_word_calls
            .set(self.any_word_calls.get().saturating_add(1_usize));
        Facts::Rows(self.words.iter().map(|&id| {
            if id == u32::MAX {
                ScreenWord::Unknown
            } else if self.emit_raw_text == Presence::Present {
                let raw = self
                    .texts
                    .get(usize::try_from(id).unwrap_or(0_usize))
                    .copied()
                    .unwrap_or(b"");
                ScreenWord::Text(TextBytes::from(raw))
            } else {
                ScreenWord::Known(TextId::from(id))
            }
        }))
    }
    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        self.test_text_calls
            .set(self.test_text_calls.get().saturating_add(1_usize));
        let idx = usize::try_from(u32::from(word)).unwrap_or(0_usize);
        let raw = self.texts.get(idx).copied().unwrap_or(b"");
        ScreenText::Direct(raw)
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

fn compiled_regex_pattern(pattern: &str) -> CompiledPattern {
    let bound = wiring::compare(Off)
        .bind(Function::Matches, TextBytes::from(pattern.as_bytes()))
        .expect("valid regex");
    CompiledPattern {
        outcome: CompiledOutcome::Ready(Arc::new(CompiledMatcher::Regex(bound))),
    }
}

fn make_program(scope: u64, patterns: &[&str]) -> WitnessProgram {
    let mut program = WitnessProgram::empty();
    program.scope_tag = ScopeTag(scope);
    let rel = wiring::relations(Off)
        .all()
        .first()
        .copied()
        .expect("catalog relation");
    program.facts.push(WitnessFact {
        relation: rel,
        family: WitnessFamily::Fact,
        key_column: Some(ColumnNumber::from(0_u32)),
        available: FactAvailability::Available,
        absent: Presence::Present,
        exact: ExactEligibility::Eligible,
    });
    for pattern in patterns {
        program.patterns.push(compiled_regex_pattern(pattern));
    }
    program
}

fn positive(index: usize) -> PatternCheck {
    PatternCheck {
        slot: PatternSlot(index),
        polarity: Polarity::Positive,
    }
}
#[test]
fn fact_column_need_caches_distinct_words_after_miss_and_resets_per_file() {
    check(&super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        Off,
    ));
}
fn check(service: &impl FactWordsServicePort) {
    let program = make_program(7_u64, &["^missing$", "^beta$", "^gamma$"]);
    let mut words = Vec::with_capacity(1000_usize);
    for idx in 0_usize..1000_usize {
        words.push(u32::try_from(idx % 2_usize).unwrap_or(0_u32));
    }
    let file = CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words,
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.start_test_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );

    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);
    assert_eq!(file.test_text_calls.get(), 2_usize);
    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(1_usize),
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);

    let next_file = CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words: vec![2_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    eval.start_test_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    assert_eq!(
        bound_words(service, &next_file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(next_file.any_word_calls.get(), 1_usize);
}

#[test]
fn fact_column_need_promotes_on_second_hit_and_handles_raw_text_uncacheable() {
    check_promotion(&super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        Off,
    ));
}
fn check_promotion(service: &impl FactWordsServicePort) {
    let program = make_program(9_u64, &["^alpha$", "^beta$", "^gamma$"]);
    let file = CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words: vec![0_u32, 0_u32, 1_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.start_test_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );

    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);
    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(1_usize),
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(file.any_word_calls.get(), 2_usize);
    assert_eq!(
        bound_words(service, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 2_usize);

    let raw_file = CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words: vec![0_u32, 1_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Present,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    eval.start_test_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    assert_eq!(
        bound_words(service, &raw_file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(
        bound_words(service, &raw_file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
}

#[derive(Clone, Default)]
struct PredicateResults(Arc<Mutex<Vec<CountAmount>>>);

impl Instruments for PredicateResults {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            crate::screen::types::ScreenPoint::ChecksFactWords.into()
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            crate::screen::types::ScreenPoint::ChecksFactWords.into()
        );
        assert_eq!(counts.len(), 1);
        assert_eq!(
            counts[0].name,
            crate::screen::types::ScreenCount::RowsOut.into()
        );
        self.0
            .lock()
            .expect("predicate results")
            .push(counts[0].value);
    }
    fn outcome(&self, _: Self::Start, _: OutcomeName) {}
}

#[test]
fn predicate_result_precedes_independent_domain_rejection() {
    let program = make_program(7_u64, &["^missing$", "^alpha$"]);
    let file = CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words: vec![0_u32],
        texts: vec![b"alpha"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.start_test_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    let results = PredicateResults::default();
    let probe = super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), results.clone()),
        results.clone(),
    );
    for (slot, expected) in [NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold]
        .into_iter()
        .enumerate()
    {
        let answer = bound_words(&probe, &file).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            PatternCheck {
                slot: PatternSlot(slot),
                polarity: Polarity::Positive,
            },
            &mut eval,
        );
        assert_eq!(answer, expected);
    }
    assert_eq!(file.any_word_calls.get(), 1);
    assert_eq!(
        *results.0.lock().expect("predicate results"),
        [0_u64, 1].map(CountAmount::from)
    );
}

fn bound_words<'a, M, F>(words: &'a M, file: &'a F) -> M::Session<'a, F>
where
    M: FactWordsServicePort,
    F: ScreenFileServicePort,
{
    M::Session::from((words, file))
}

#[test]
fn tag_slot_table_reuses_matching_slot_handles_4096_collision_and_bypasses_unsupported_scope() {
    let mut cache = TagSlotTable::default();
    let file = collision_fixture();
    let worker = word_worker();
    let session = bound_words(&worker, &file);
    let known = compiled_regex_pattern("^match$");
    let refused = CompiledPattern {
        outcome: CompiledOutcome::Refused,
    };
    let mut probe = |scope, predicate, subject, pattern| {
        let prepared = PreparedTagProbe::from((&mut cache, scope, predicate));
        session.match_compiled_word_in_cache(
            CompiledWordMatcher {
                prepared,
                polarity: Polarity::Positive,
                pattern,
            },
            subject,
            &mut cache,
        )
    };

    let scope = ScopeTag(0x1234_5678_0000_0001_u64);
    let first = probe(scope, Count::from(2_usize), TextId::from(10_u32), &known);
    let second = probe(scope, Count::from(2_usize), TextId::from(10_u32), &known);
    assert_eq!(
        first,
        PatternMatch::Matches,
        "initial probe must compute verdict"
    );
    assert_eq!(
        second,
        PatternMatch::Matches,
        "matching tag must hit cached verdict"
    );
    assert_eq!(
        file.test_text_calls.get(),
        1_usize,
        "cached slot must not recompute"
    );

    let collided = probe(
        scope,
        Count::from(2_usize),
        TextId::from(10_u32 + 4096_u32),
        &known,
    );
    assert_eq!(
        collided,
        PatternMatch::Misses,
        "colliding ID differing by 4096 must recompute"
    );
    assert_eq!(
        file.test_text_calls.get(),
        2_usize,
        "collision must trigger recomputation"
    );

    let displaced = probe(scope, Count::from(2_usize), TextId::from(10_u32), &known);
    assert_eq!(
        displaced,
        PatternMatch::Matches,
        "displaced slot must recompute after eviction"
    );
    assert_eq!(
        file.test_text_calls.get(),
        3_usize,
        "evicted ID must recompute"
    );

    // Unknown (None) must NOT be cached and must not overwrite a cached slot.
    let unknown_a = probe(scope, Count::from(3_usize), TextId::from(77_u32), &refused);
    let unknown_b = probe(scope, Count::from(3_usize), TextId::from(77_u32), &known);
    assert_eq!(
        unknown_a,
        PatternMatch::Unknown,
        "unknown outcome must return None"
    );
    assert_eq!(
        unknown_b,
        PatternMatch::Misses,
        "unknown outcome must never be cached as Matches"
    );
    assert_eq!(
        file.test_text_calls.get(),
        5_usize,
        "unknown outcome must recompute"
    );

    let unsupported = ScopeTag(UNSUPPORTED_SCOPE);
    let _bypass_a = probe(
        unsupported,
        Count::from(0_usize),
        TextId::from(1_u32),
        &known,
    );
    let _bypass_b = probe(
        unsupported,
        Count::from(0_usize),
        TextId::from(1_u32),
        &known,
    );
    assert_eq!(
        file.test_text_calls.get(),
        7_usize,
        "unsupported scope must bypass cache on every probe"
    );
}

fn collision_fixture() -> CountingWordFile<impl TreeReadServicePort> {
    let mut texts: Vec<&'static [u8]> = vec![b"miss"; 4107];
    texts[10] = b"match";
    CountingWordFile {
        tree: wiring::trees(Off).empty(),
        words: Vec::new(),
        texts,
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::default(),
        test_text_calls: Cell::default(),
    }
}

fn word_worker() -> impl FactWordsServicePort {
    super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        Off,
    )
}

#[test]
fn malformed_words_cannot_certify_a_miss() {
    let worker = word_worker();
    let program = make_program(8_u64, &["^target$"]);
    let mut file = collision_fixture();
    file.words = vec![0, 1];
    let evaluate = |source: &_| {
        bound_words(&worker, source).evaluate(
            &program,
            FactSlot(0),
            ColumnNumber::from(1),
            positive(0),
            &mut WitnessEvalState::default(),
        )
    };
    assert_eq!(evaluate(&file), NeedMemoAnswer::Empty);
    file.words.push(u32::MAX);
    assert_eq!(evaluate(&file), NeedMemoAnswer::MayHold);
}
