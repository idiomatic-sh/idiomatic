//! Tests for witness domain/need evaluation and lazy fact index reuse.

use super::schema::{eval_domain, eval_need};
use super::types::{BitHit, DomainMemoAnswer, DomainPrecision, NeedMemoAnswer, WitnessEvalState};
use crate::screen::concepts::compile::types::{
    DomainId, ExactEligibility, FactAvailability, FactColumnFilter, FactSlot, NeedId, ScreenDomain,
    ScreenNeed, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::patterns::types::PatternText;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenWord, WordMatch, WordScan,
};
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::FrontierPlace;
use ryo_plan::BindingNumber;
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_symbols::{TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, Position, RowCount, RowNumber, StoredRead,
    TableColumns,
};
use ryo_tree::{FileTree, Presence};
use std::sync::atomic::{AtomicUsize, Ordering};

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
    fn read_in_part(&self) -> &[Relation] {
        &[]
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        RowsKnown::Unknown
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

#[test]
fn lazy_fact_index_builds_once_per_file_and_rebuilds_on_file_reset() {
    let mut program = WitnessProgram::empty();
    let state = program.as_mut();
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
        Count::from(program.as_ref().needs.len()),
        Count::from(program.as_ref().domains.len()),
        Count::from(program.as_ref().facts.len()),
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
        Count::from(program.as_ref().needs.len()),
        Count::from(program.as_ref().domains.len()),
        Count::from(program.as_ref().facts.len()),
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
    let state = program.as_mut();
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
        .push(ScreenDomain::Kind(ryo_tree::KindBits::from(1_u16)));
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
        Count::from(program.as_ref().needs.len()),
        Count::from(program.as_ref().domains.len()),
        Count::from(program.as_ref().facts.len()),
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
        use ryo_tree::TreeWrite as _;
        let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
        writer.enter_node(
            ryo_tree::KindBits::from(1_u16),
            ryo_tree::FieldCode::from(0_u16),
            ryo_table::Offset::from(0_u32),
        );
        writer.leave_node(ryo_table::Offset::from(4_u32));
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
        Count::from(program.as_ref().needs.len()),
        Count::from(program.as_ref().domains.len()),
        Count::from(program.as_ref().facts.len()),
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
