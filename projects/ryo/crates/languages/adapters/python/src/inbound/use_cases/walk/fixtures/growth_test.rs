//! Growth checks for Python's fillers across the 5 generated shapes.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::{self as grown, contract as walking, contracts};
use crate::fixtures::{GrownShape, SHAPES};
use ryo_language::CatalogServicePort as _;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FileSummary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;
use std::collections::BTreeMap;

/// Target element count of the smaller generated file.
const ELEMENTS: Count = Count(2_048_usize);

/// Multiplier between the smaller and larger generated files.
const SCALE: usize = 4_usize;

/// Visitor recording element count and row counts for every answered catalog relation.
struct CountVisitor<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Shared words layer.
    words: &'a mut Dictionary,
    /// Total elements written to the tree.
    elements: usize,
    /// Row counts per answered catalog relation.
    counts: BTreeMap<Relation, usize>,
}

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for CountVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = contracts::policies(QuietKit);
        let bound = contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        self.elements = usize::from(FileSummary::from(file.tree).elements);
        for &relation in ryo_provider_fixtures::catalog(QuietKit).all() {
            let demand = walking::whole_demand(relation);
            let mut sink = ColumnSink::default();
            let answer = contracts::fill(&mut facts, relation, &demand, self.words, &mut sink);
            if !matches!(answer, FactAnswer::Refused(_)) {
                let row_count = sink.columns.first().map_or(0_usize, Vec::len);
                let _previous: Option<usize> = self.counts.insert(relation, row_count);
            }
        }
    }
}

/// Measures element count and per-relation row counts for one shape and target element size.
fn measure(
    shape: GrownShape,
    asked: Count,
) -> Result<(usize, BTreeMap<Relation, usize>), WalkError> {
    let walk = contracts::walk();
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = walk.parser_scratch();
    let mut words = match walking::walk_words(&walk) {
        Ok(words) => words,
        Err(_error) => return Err(WalkError::Library),
    };
    Dictionaries::clear(&ryo_provider_fixtures::dictionaries(QuietKit), &mut words);
    let source = grown::grown_source(shape, asked);
    let mut visitor = CountVisitor {
        worker: &walk,
        words: &mut words,
        elements: 0_usize,
        counts: BTreeMap::new(),
    };
    walking::walked_with(
        &walk,
        "grown.py",
        source.as_bytes(),
        &mut table,
        &mut scratch,
        &mut visitor,
    )?;
    Ok((visitor.elements, visitor.counts))
}

/// Checks linear growth between `ELEMENTS` and `SCALE * ELEMENTS` for `shape`.
fn check_shape(shape: GrownShape) -> Result<String, WalkError> {
    let (small_elems, small_rows) = measure(shape, ELEMENTS)?;
    let large_target = Count::from(usize::from(ELEMENTS).saturating_mul(SCALE));
    let (large_elems, large_rows) = measure(shape, large_target)?;
    let mut faults = Vec::new();
    if small_elems == 0_usize || large_elems < small_elems.saturating_mul(3_usize) {
        faults.push(format!(
            "{shape:?}: elements did not scale ({small_elems} -> {large_elems})"
        ));
    }
    for (relation, &small_count) in &small_rows {
        let large_count = large_rows.get(relation).copied().unwrap_or(0_usize);
        let limit = small_count.saturating_mul(6_usize).saturating_add(16_usize);
        if large_count > limit && small_count > 0_usize {
            faults.push(format!(
                "{shape:?}/{relation:?}: super-linear growth {small_count} -> {large_count} (limit {limit})"
            ));
        }
    }
    Ok(faults.join("\n"))
}

/// Checks that every filled catalog relation produces rows on at least one generated shape.
fn check_coverage() -> Result<String, WalkError> {
    let mut ever_nonzero: BTreeMap<Relation, bool> = BTreeMap::new();
    for shape in SHAPES {
        let (_, counts) = measure(shape, ELEMENTS)?;
        for (relation, count) in counts {
            let entry = ever_nonzero.entry(relation).or_insert(false);
            if count > 0_usize {
                *entry = true;
            }
        }
    }
    let missing: Vec<Relation> = ever_nonzero
        .into_iter()
        .filter_map(|(relation, seen)| (!seen).then_some(relation))
        .collect();
    if missing.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!(
            "relations with zero rows across all shapes: {missing:?}"
        ))
    }
}

/// Checks that each generated shape produces elements within a reasonable band of `ELEMENTS`.
fn check_sizes() -> Result<String, WalkError> {
    let mut faults = Vec::new();
    let target = usize::from(ELEMENTS);
    for shape in SHAPES {
        let (elements, _) = measure(shape, ELEMENTS)?;
        if elements < target / 2_usize || elements > target.saturating_mul(2_usize) {
            faults.push(format!(
                "{shape:?}: unexpected size {elements} for target {target}"
            ));
        }
    }
    Ok(faults.join("\n"))
}

#[derive(Clone, Copy, Debug)]
enum Given {
    /// Linear scaling check for one generated shape.
    Shape(GrownShape),
    /// Coverage across all shapes for filled catalog relations.
    Coverage,
    /// Element sizes at target scale for all shapes.
    Sizes,
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("statements_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::Shape(GrownShape::Statements),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("scopes_in_scopes_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::Shape(GrownShape::Scopes),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("one_long_expression_grows_linearly"),
        word: Word::Succeeds,
        input: || Given::Shape(GrownShape::Expression),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("many_names_in_one_scope_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::Shape(GrownShape::Names),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("refused_statements_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::Shape(GrownShape::Errors),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_filled_relation_is_exercised_across_shapes"),
        word: Word::Succeeds,
        input: || Given::Coverage,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_grown_source_reaches_requested_element_scale"),
        word: Word::Succeeds,
        input: || Given::Sizes,
        expect: Expect::Value(String::new()),
    },
];
fn subject(asked: Input) -> Result<Value, Failure> {
    match asked {
        Given::Shape(shape) => check_shape(shape),
        Given::Coverage => check_coverage(),
        Given::Sizes => check_sizes(),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
