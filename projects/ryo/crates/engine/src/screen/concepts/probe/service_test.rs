//! Tests for bitset position iteration and direct byte pattern matching.

use super::interface::ProbeServicePort;
use super::service::{eval_fact_domain, for_each_position, match_word_cached};
use super::types::PatternCheck;
use crate::screen::concepts::compile::types::{
    ExactEligibility, FactAvailability, FactColumnFilter, FactSlot, PatternSlot, Polarity,
    ScreenDomain, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::fact_words;
use crate::screen::concepts::fact_words::interface::FactWordsServicePort as _;
use crate::screen::concepts::patterns::service::match_bytes_direct;
use crate::screen::concepts::patterns::types::{CompiledOutcome, CompiledPattern, PatternMatch};
use crate::screen::concepts::position_set::interface::PositionSet as _;
use crate::screen::concepts::witness_run::types::{
    DomainMemoAnswer, NeedMemoAnswer, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::witness_scratch::interface::WitnessScratch as _;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenWord, WordMatch, WordScan,
};
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use instrumentation::Off;
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::{CatalogService, catalog::interface::Catalog as _, catalog::types::Relation};
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, Position, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
};
use ryo_tree::tree_read::types::Presence;
use ryo_tree::{
    tree_read::interface::TreeReadServicePort, trees::interface::TreesServicePort as _,
};

#[test]
fn for_each_position_visits_all_set_bits_in_order_and_refused_pattern_passes() {
    let mut mask = WitnessBitMask::default();
    mask.insert_position(Position::from(70_u32));
    mask.insert_position(Position::from(3_u32));
    let mut visited = Vec::new();
    for_each_position(&mask, |pos| visited.push(pos));
    assert_eq!(
        visited,
        vec![Position::from(3_u32), Position::from(70_u32)],
        "for_each_position must yield set positions in ascending order"
    );

    let mut program = WitnessProgram::empty();
    program.patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    assert_eq!(
        match_bytes_direct(
            &program,
            PatternSlot(0_usize),
            TextBytes::from(b"demo".as_slice()),
            Polarity::Positive,
        ),
        PatternMatch::Unknown,
        "refused pattern must explicitly report Unknown"
    );
}

#[derive(Clone, Copy)]
struct HugeKeyReader<'a> {
    keys: &'a [u64],
    vals: &'a [u64],
}
#[derive(Clone, Copy)]
struct SliceCol<'a>(&'a [u64]);
impl ColumnRead for SliceCol<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        CellWord::from(self.0.get(idx).copied().unwrap_or(0_u64))
    }
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        ryo_table::table::types::DirectSlice::Translated
    }
}
impl StoredRead for HugeKeyReader<'_> {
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
impl TableColumns for HugeKeyReader<'_> {
    type Cursor<'c>
        = SliceCol<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        if u32::from(column) == 0_u32 {
            SliceCol(self.keys)
        } else {
            SliceCol(self.vals)
        }
    }
}

struct HugeKeyFile<T> {
    tree: T,
    keys: Vec<u64>,
    vals: Vec<u64>,
}
impl<T: TreeReadServicePort> ScreenFile for HugeKeyFile<T> {
    type Reader<'r> = HugeKeyReader<'r>;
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
        SourcePath::from("src/huge.ext")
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
        if self.keys.is_empty() {
            RowsKnown::NoRows
        } else {
            RowsKnown::Rows
        }
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        Facts::Rows(HugeKeyReader {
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
        test(TextBytes::from(b"demo".as_slice()))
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
fn huge_fact_keys_fall_back_to_unconstrained_and_unknown_pattern_returns_may_hold() {
    let mut program = WitnessProgram::empty();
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
    program.patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    let file = HugeKeyFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        keys: vec![u64::from(u32::MAX - 1_u32)],
        vals: vec![7_u64],
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );

    // Huge key near u32::MAX must NOT allocate a 512 MB bitmask; must return Unconstrained.
    let unfiltered = eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: None,
        },
        &file,
        &mut eval,
    );
    assert!(matches!(unfiltered, DomainMemoAnswer::Unconstrained));
    let filtered = eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: Some(FactColumnFilter {
                column: ColumnNumber::from(1_u32),
                literals: vec![TextId::from(7_u32)].into_boxed_slice(),
            }),
        },
        &file,
        &mut eval,
    );
    assert!(matches!(filtered, DomainMemoAnswer::Unconstrained));

    // Refused pattern returns PatternMatch::Unknown, Unconstrained domain, and MayHold need.
    assert_eq!(
        match_word_cached(
            &program,
            PatternSlot(0_usize),
            TextId::from(7_u32),
            Polarity::Positive,
            &file,
            &mut eval
        ),
        PatternMatch::Unknown
    );
    assert_eq!(
        fact_words::factory::new(Off).evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            PatternCheck {
                slot: PatternSlot(0_usize),
                polarity: Polarity::Positive
            },
            &file,
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
}

#[test]
fn fact_column_index_returns_all_matching_positions_for_duplicate_values() {
    let mut program = WitnessProgram::empty();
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
    let file = HugeKeyFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        keys: vec![2_u64, 5_u64, 9_u64, 12_u64],
        vals: vec![7_u64, 8_u64, 7_u64, 99_u64],
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    let answer = eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: Some(FactColumnFilter {
                column: ColumnNumber::from(1_u32),
                literals: vec![TextId::from(7_u32), TextId::from(8_u32)].into_boxed_slice(),
            }),
        },
        &file,
        &mut eval,
    );
    let DomainMemoAnswer::Nodes { mask, .. } = answer else {
        panic!("expected exact node mask for filtered fact domain");
    };
    let present: Vec<u32> = (0_u32..16_u32)
        .filter(|&raw| {
            mask.contains_position(Position::from(raw))
                == crate::screen::concepts::witness_run::types::BitHit::Present
        })
        .collect();
    assert_eq!(
        present,
        vec![2_u32, 5_u32, 9_u32],
        "flat FactColumnIndex must collect all duplicate and multi-literal matches"
    );
}

#[test]
fn only_non_skipped_bindings_without_witnesses_survive() {
    check(&super::factory::new(Off));
}
fn check(service: &impl ProbeServicePort) {
    let file = HugeKeyFile {
        tree: ryo_tree::factory::new(
            Off,
            ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
                Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            )),
        )
        .empty(),
        keys: vec![u64::from(u32::MAX - 1_u32)],
        vals: vec![7_u64],
    };

    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: crate::screen::concepts::clauses::types::ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: rustc_hash::FxHashMap::default(),
        word_intern_bindings: rustc_hash::FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
    ];
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Skip, Verdict::ExactCandidate];
    assert_eq!(
        service.resolve(&screens, &bindings, &file, &mut scratch, &mut verdicts),
        Count::from(1_usize)
    );
    assert_eq!(verdicts, [Verdict::Skip, Verdict::Run]);
    assert_eq!(scratch.eval.active_bindings, Vec::<Count>::new());
}
