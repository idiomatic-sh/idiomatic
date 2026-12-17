//! Tests for bitset position iteration and direct byte pattern matching.
use super::interface::ProbeServicePort;
use crate::scan::service_test as wiring;
use crate::screen::concepts::fact_words::interface::{
    FactWordsServicePort, FactWordsSessionServicePort as _,
};
use crate::screen::types::NodeSet;
use core::iter::Empty;

use super::types::PatternCheck;
use crate::screen::concepts::clauses::types::ClauseTable;
use crate::screen::concepts::compile::types::{
    ExactEligibility, FactAvailability, FactColumnFilter, FactSlot, PatternSlot, Polarity,
    ScreenDomain, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::fact_words;

use crate::screen::concepts::probe::interface::ProbeSessionServicePort as _;
use crate::screen::concepts::probe::types::CompiledWordMatcher;
use crate::screen::concepts::witness_run::types::PreparedTagProbe;
use crate::screen::concepts::witness_run::types::{
    BitHit, DomainMemoAnswer, NeedMemoAnswer, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort as _;
use crate::screen::concepts::word_patterns::types::{
    CompiledOutcome, CompiledPattern, PatternMatch,
};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::ScreenText;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenScratch, ScreenWord, Screens, Verdict,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, Position, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{FileColumns, KindsPresent, Presence};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::borrow::Cow;

#[test]
fn for_each_position_visits_all_set_bits_in_order_and_refused_pattern_passes() {
    let mut mask = WitnessBitMask::default();
    mask.extend([Position::from(70_u32)]);
    mask.extend([Position::from(3_u32)]);
    let visited: Vec<_> = NodeSet::from_words(&mask.words).into_iter().collect();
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
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off)
            .match_bytes_direct(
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
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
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
impl<T: TreeReadServicePort> ScreenFileServicePort for HugeKeyFile<T> {
    type Reader<'r> = HugeKeyReader<'r>;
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
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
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
    fn word_column(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        Facts::<Empty<ScreenWord<'_>>>::Unknown
    }
    fn word_text(&self, _word: TextId) -> ScreenText<'_> {
        ScreenText::Direct(b"demo".as_slice())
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
    program.patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    let file = HugeKeyFile {
        tree: wiring::trees(Off).empty(),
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
    let unfiltered = bound_words(
        &fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        &file,
    )
    .eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: None,
        },
        &mut eval,
    );
    assert!(matches!(unfiltered, DomainMemoAnswer::Unconstrained));
    let filtered = bound_words(
        &fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        &file,
    )
    .eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: Some(FactColumnFilter {
                column: ColumnNumber::from(1_u32),
                literals: vec![TextId::from(7_u32)].into_boxed_slice(),
            }),
        },
        &mut eval,
    );
    assert!(matches!(filtered, DomainMemoAnswer::Unconstrained));

    // Refused pattern returns PatternMatch::Unknown, Unconstrained domain, and MayHold need.
    assert_eq!(
        bound_words(
            &fact_words::factory::new(
                crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
                Off
            ),
            &file
        )
        .match_compiled_word_in_cache(
            CompiledWordMatcher {
                prepared: PreparedTagProbe::from((
                    &mut eval.tag_cache,
                    program.scope_tag,
                    Count::from(0_usize)
                )),
                polarity: Polarity::Positive,
                pattern: &program.patterns[0]
            },
            TextId::from(7_u32),
            &mut eval.tag_cache
        ),
        PatternMatch::Unknown
    );
    assert_eq!(
        bound_words(
            &fact_words::factory::new(
                crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
                Off
            ),
            &file
        )
        .evaluate(
            &program,
            FactSlot(0_usize),
            ColumnNumber::from(1_u32),
            PatternCheck {
                slot: PatternSlot(0_usize),
                polarity: Polarity::Positive
            },
            &mut eval
        ),
        NeedMemoAnswer::MayHold
    );
}

#[test]
fn fact_column_index_returns_all_matching_positions_for_duplicate_values() {
    let mut program = WitnessProgram::empty();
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
    let file = HugeKeyFile {
        tree: wiring::trees(Off).empty(),
        keys: vec![2_u64, 5_u64, 9_u64, 12_u64],
        vals: vec![7_u64, 8_u64, 7_u64, 99_u64],
    };
    let mut eval = WitnessEvalState::default();
    eval.reset_file(
        Count::from(2_usize),
        Count::from(2_usize),
        Count::from(1_usize),
    );
    let answer = bound_words(
        &fact_words::factory::new(
            crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
            Off,
        ),
        &file,
    )
    .eval_fact_domain(
        &program,
        &ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: Some(FactColumnFilter {
                column: ColumnNumber::from(1_u32),
                literals: vec![TextId::from(7_u32), TextId::from(8_u32)].into_boxed_slice(),
            }),
        },
        &mut eval,
    );
    let DomainMemoAnswer::Nodes { mask, .. } = answer else {
        panic!("expected exact node mask for filtered fact domain");
    };
    let present: Vec<u32> = (0_u32..16_u32)
        .filter(|&raw| mask.contains_position(Position::from(raw)) == BitHit::Present)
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
        tree: wiring::trees(Off).empty(),
        keys: vec![u64::from(u32::MAX - 1_u32)],
        vals: vec![7_u64],
    };

    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let bindings = [
        BindingNumber(Count::from(0_usize)),
        BindingNumber(Count::from(1_usize)),
    ];
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Skip, Verdict::ExactCandidate];
    assert_eq!(
        with_probe(service, &file, &mut scratch).resolve(&screens, &bindings, &mut verdicts),
        Count::from(1_usize)
    );
    assert_eq!(verdicts, [Verdict::Skip, Verdict::Run]);
    assert_eq!(scratch.eval.active_bindings, Vec::<Count>::new());
}

fn with_probe<'a, S: ProbeServicePort, F: ScreenFileServicePort>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F> {
    S::Session::from((owner, file, buffers))
}

fn bound_words<'a, M: FactWordsServicePort, F: ScreenFileServicePort>(
    words: &'a M,
    file: &'a F,
) -> M::Session<'a, F> {
    M::Session::from((words, file))
}
