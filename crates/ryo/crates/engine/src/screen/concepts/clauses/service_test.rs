//! Tests for `ClausesService`, bitmap intersection, sparse field projection, and early skip.

use super::interface::Clauses as _;
use super::schema::{intern_shape_clause, intern_word_clause};
use super::service::ClausesService;
use super::types::{
    BindingClausePlan, ClauseSpelling, ClauseTable, CutStatus, EarlyRetireEligibility, RawClause,
    UnsatisfiableFlag,
};
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenScratch, ScreenWord, Screens, ScreensState, Verdict, WordMatch, WordScan,
};
use bumpalo::Bump;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::FrontierPlace;
use ryo_plan::BindingNumber;
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_symbols::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, NameText, Offset, RowCount, RowNumber,
    StoredRead, TableColumns,
};
use ryo_tree::{FieldCode, FileTree, KindBits, Presence, TreeWrite as _};
use std::collections::BTreeSet;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Copy)]
struct DummyReader;
#[derive(Clone, Copy)]
struct DummyCursor;
impl ColumnRead for DummyCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl StoredRead for DummyReader {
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
impl TableColumns for DummyReader {
    type Cursor<'c> = DummyCursor;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        DummyCursor
    }
}

struct CountingFile<'a> {
    tree: FileTree,
    words: Vec<TextId>,
    words_asked: AtomicUsize,
    facts_asked: AtomicUsize,
    rows_known_asked: AtomicUsize,
    any_word_asked: AtomicUsize,
    complete: Completeness,
    partials: Vec<Relation>,
    field_words: &'a [CellWord],
}

impl ScreenFile for CountingFile<'_> {
    type Tree = FileTree;
    type Reader<'r>
        = DummyReader
    where
        Self: 'r;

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
        let _prev = self.words_asked.fetch_add(1_usize, Ordering::SeqCst);
        PositionWords::Projected(&self.words)
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> &[Relation] {
        &self.partials
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        let _prev = self.rows_known_asked.fetch_add(1_usize, Ordering::SeqCst);
        RowsKnown::Unknown
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        let _prev = self.facts_asked.fetch_add(1_usize, Ordering::SeqCst);
        Facts::Unknown
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        _test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        let _prev = self.any_word_asked.fetch_add(1_usize, Ordering::SeqCst);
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
        self.field_words
    }
    fn find(&self, _spelling: TextBytes<'_>) -> TextLookup {
        TextLookup::Missing
    }
    fn projection_domain(&self, _binding: BindingNumber, _place: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

fn build_tree(kinds: &[u16], fields: &[u16]) -> FileTree {
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(16_usize));
    for (&kind, &field) in kinds.iter().zip(fields.iter()) {
        writer.enter_node(
            KindBits::from(kind),
            FieldCode::from(field),
            Offset::from(0_u32),
        );
    }
    for _ in kinds {
        writer.leave_node(Offset::from(1_u32));
    }
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    tree
}

fn counting_file(
    tree: FileTree,
    complete: Completeness,
    field_words: &[CellWord],
) -> CountingFile<'_> {
    CountingFile {
        tree,
        words: Vec::new(),
        words_asked: AtomicUsize::new(0_usize),
        facts_asked: AtomicUsize::new(0_usize),
        rows_known_asked: AtomicUsize::new(0_usize),
        any_word_asked: AtomicUsize::new(0_usize),
        complete,
        partials: Vec::new(),
        field_words,
    }
}

#[test]
fn a_missing_shape_leaves_word_projection_unasked_and_reads_no_facts() {
    let mut table = ClauseTable::default();
    let mut shape_dedup = FxHashMap::default();
    let mut word_dedup = FxHashMap::default();
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let kinds_vocab = [NameText::from("alpha"), NameText::from("beta")];
    let fields_vocab = [NameText::from("body")];

    let missing_shape = intern_shape_clause(
        &RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
            "k:beta",
        ))]))),
        &kinds_vocab,
        &fields_vocab,
        &mut table.shape_clauses,
        &mut shape_dedup,
    );
    let word_clause = intern_word_clause(
        &RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
            "target",
        ))]))),
        &mut dict,
        &mut table.word_clauses,
        &mut word_dedup,
    );
    let binding = BindingNumber(Count::from(0_usize));
    let _old = table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape_clauses: vec![missing_shape].into_boxed_slice(),
            word_clauses: vec![word_clause].into_boxed_slice(),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens::from(ScreensState {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
    let word_zero = CellWord::from(10_u64);
    let file = counting_file(
        build_tree(&[0_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        core::slice::from_ref(&word_zero),
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "missing shape under complete coverage must retire eligible binding as Skip"
    );
    assert_eq!(
        file.words_asked.load(Ordering::SeqCst),
        0_usize,
        "missing shape must leave word projection unasked"
    );
    assert_eq!(
        file.facts_asked.load(Ordering::SeqCst)
            + file.rows_known_asked.load(Ordering::SeqCst)
            + file.any_word_asked.load(Ordering::SeqCst),
        0_usize,
        "contents pass must never call facts, rows_known, or any_word"
    );
}

#[test]
fn incomplete_alternatives_cannot_prove_absence_and_sparse_field_codes_work() {
    let mut table = ClauseTable::default();
    let mut shape_dedup = FxHashMap::default();
    let kinds_vocab = [NameText::from("left")];
    let mut fields_vocab = vec![NameText::from("pad"); 301_usize];
    if let Some(slot) = fields_vocab.get_mut(300_usize) {
        *slot = NameText::from("sparse_field");
    }
    let alt_clause = intern_shape_clause(
        &RawClause(Arc::new(BTreeSet::from([
            ClauseSpelling(Box::from("k:left")),
            ClauseSpelling(Box::from("f:sparse_field")),
        ]))),
        &kinds_vocab,
        &fields_vocab,
        &mut table.shape_clauses,
        &mut shape_dedup,
    );
    let binding = BindingNumber(Count::from(1_usize));
    let _old = table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape_clauses: vec![alt_clause].into_boxed_slice(),
            word_clauses: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens::from(ScreensState {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
    let arena = Bump::new();
    let field_words = arena.alloc_slice_fill_with(301_usize, |idx| {
        CellWord::from(u64::try_from(idx).unwrap_or(0_u64))
    });
    let partial_file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Partial,
            words: ProjectionCoverage::Complete,
        },
        field_words,
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &partial_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "incomplete field alternative must not prove absence"
    );

    let sparse_file = counting_file(
        build_tree(&[1_u16], &[300_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        field_words,
    );
    service.contents(
        &screens,
        &[binding],
        &sparse_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "sparse field code 300 outside dense prefix must satisfy clause"
    );
}

#[test]
fn cut_bindings_are_never_skipped_by_contents() {
    let binding = BindingNumber(Count::from(1_usize));
    let rel = CatalogService.all().first().copied();
    let mut cut_table = ClauseTable::default();
    let _old = cut_table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::Cut,
            filled_reads: rel.into_iter().collect(),
            has_late_reads: Presence::Absent,
        },
    );
    let cut_screens = Screens::from(ScreensState {
        program: WitnessProgram::empty(),
        clauses: cut_table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    });
    let file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&cut_screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "cut binding must never be skipped by contents"
    );
}
