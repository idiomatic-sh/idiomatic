//! Unit tests for per-file distinct fact-word caching in `eval_fact_column_need`.

use super::interface::FactWordsServicePort;
use crate::screen::concepts::compile::types::{
    ExactEligibility, FactAvailability, FactSlot, PatternSlot, Polarity, ScopeTag, WitnessFact,
    WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::patterns::types::{CompiledMatcher, CompiledOutcome, CompiledPattern};
use crate::screen::concepts::probe::types::PatternCheck;
use crate::screen::concepts::witness_run::types::{NeedMemoAnswer, WitnessEvalState};
use crate::screen::concepts::witness_scratch::interface::WitnessScratch as _;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenWord, WordMatch, WordScan,
};
use instrumentation::Off;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{CompareService, CompareServicePort as _, FrontierPlace, Function};
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::{CatalogService, catalog::interface::Catalog as _, catalog::types::Relation};
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
};
use ryo_tree::tree_read::types::Presence;
use ryo_tree::{
    tree_read::interface::TreeReadServicePort, trees::interface::TreesServicePort as _,
};
use std::cell::Cell;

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

impl<T: TreeReadServicePort> ScreenFile for CountingWordFile<T> {
    type Reader<'r> = EmptyReader;

    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns {
        self.tree.as_ref()
    }
    fn intersects(&self, kinds: &ryo_tree::tree_read::types::KindsPresent) -> Presence {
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
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]> {
        std::borrow::Cow::Borrowed(&[])
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        RowsKnown::Rows
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        Facts::Unknown
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        self.any_word_calls
            .set(self.any_word_calls.get().saturating_add(1_usize));
        for &id in &self.words {
            let cell = if self.emit_raw_text == Presence::Present {
                let raw = self
                    .texts
                    .get(usize::try_from(id).unwrap_or(0_usize))
                    .copied()
                    .unwrap_or(b"");
                ScreenWord::Text(TextBytes::from(raw))
            } else {
                ScreenWord::Known(TextId::from(id))
            };
            if test(cell) == WordMatch::Matches {
                return WordScan::Matched;
            }
        }
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        self.test_text_calls
            .set(self.test_text_calls.get().saturating_add(1_usize));
        let idx = usize::try_from(u32::from(word)).unwrap_or(0_usize);
        let raw = self.texts.get(idx).copied().unwrap_or(b"");
        test(TextBytes::from(raw))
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
    let bound = CompareService::new(ryo_operators::FunctionItems::all(), Off)
        .bind(Function::Matches, TextBytes::from(pattern.as_bytes()))
        .expect("valid regex");
    CompiledPattern {
        outcome: CompiledOutcome::Ready(std::sync::Arc::new(CompiledMatcher::Regex(bound))),
    }
}

fn make_program(scope: u64, patterns: &[&str]) -> WitnessProgram {
    let mut program = WitnessProgram::empty();
    program.scope_tag = ScopeTag(scope);
    let rel = CatalogService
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
    check(&super::factory::new(Off));
}
fn check(service: &impl FactWordsServicePort) {
    let program = make_program(7_u64, &["^missing$", "^beta$", "^gamma$"]);
    let mut words = Vec::with_capacity(1000_usize);
    for idx in 0_usize..1000_usize {
        words.push(u32::try_from(idx % 2_usize).unwrap_or(0_u32));
    }
    let file = CountingWordFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        words,
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );

    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);
    assert_eq!(file.test_text_calls.get(), 2_usize);
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(1_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);

    let next_file = CountingWordFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        words: vec![2_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &next_file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(next_file.any_word_calls.get(), 1_usize);
}

#[test]
fn fact_column_need_promotes_on_second_hit_and_handles_raw_text_uncacheable() {
    check_promotion(&super::factory::new(Off));
}
fn check_promotion(service: &impl FactWordsServicePort) {
    let program = make_program(9_u64, &["^alpha$", "^beta$", "^gamma$"]);
    let file = CountingWordFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        words: vec![0_u32, 0_u32, 1_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );

    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(file.any_word_calls.get(), 1_usize);
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(1_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(file.any_word_calls.get(), 2_usize);
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &file,
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
    assert_eq!(file.any_word_calls.get(), 2_usize);

    let raw_file = CountingWordFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        words: vec![0_u32, 1_u32],
        texts: vec![b"alpha", b"beta", b"gamma"],
        emit_raw_text: Presence::Present,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(0_usize),
            &raw_file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
    assert_eq!(
        service.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            positive(2_usize),
            &raw_file,
            &mut eval
        ),
        NeedMemoAnswer::Empty
    );
}

#[derive(Clone, Default)]
struct PredicateResults(std::sync::Arc<std::sync::Mutex<Vec<instrumentation::CountAmount>>>);

impl instrumentation::Instruments for PredicateResults {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            crate::screen::types::ScreenPoint::ChecksFactWords.into()
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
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
    fn outcome(&self, _: Self::Start, _: instrumentation::OutcomeName) {}
}

#[test]
fn predicate_result_precedes_independent_domain_rejection() {
    let program = make_program(7_u64, &["^missing$", "^alpha$"]);
    let file = CountingWordFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        words: vec![0_u32],
        texts: vec![b"alpha"],
        emit_raw_text: Presence::Absent,
        any_word_calls: Cell::new(0_usize),
        test_text_calls: Cell::new(0_usize),
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    let results = PredicateResults::default();
    let probe = super::factory::new(results.clone());
    for (slot, expected) in [NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold]
        .into_iter()
        .enumerate()
    {
        let answer = probe.evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            PatternCheck {
                slot: PatternSlot(slot),
                polarity: Polarity::Positive,
            },
            &file,
            &mut eval,
        );
        assert_eq!(answer, expected);
    }
    assert_eq!(file.any_word_calls.get(), 1);
    assert_eq!(
        *results.0.lock().expect("predicate results"),
        [0_u64, 1].map(instrumentation::CountAmount::from)
    );
}
