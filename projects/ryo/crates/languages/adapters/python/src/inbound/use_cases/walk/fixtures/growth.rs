//! Growth checks for Python's fillers across the 5 generated shapes.

use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::grown::{GrownShape, SHAPES, grown_source};
use crate::fixtures::walking::{walk_words, walked_with, whole_demand};
use ryo_language::{
    Catalog as _, CatalogService, Count, Dictionary, FactAnswer, FactSource as _, Relation,
    TreeRead as _, WalkError,
};
use std::collections::BTreeMap;

/// Target element count of the smaller generated file.
const ELEMENTS: Count = ryo_language::count_from_le_bytes((2_048_usize).to_le_bytes());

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

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for CountVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        self.elements = usize::from(file.tree.element_count());
        for &relation in CatalogService.all() {
            let demand = whole_demand(relation);
            let mut sink = ColumnSink::default();
            let answer = facts.fill(relation, &demand, self.words, &mut sink);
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
    let walk = python_walk();
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut scratch = PythonWalkScratch::default();
    let mut words = match walk_words(&walk) {
        Ok(words) => words,
        Err(_error) => return Err(WalkError::Library),
    };
    ryo_language::Dictionaries::clear(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &mut words,
    );
    let source = grown_source(shape, asked);
    let mut visitor = CountVisitor {
        worker: &walk,
        words: &mut words,
        elements: 0_usize,
        counts: BTreeMap::new(),
    };
    walked_with(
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
pub(in super::super) fn check_shape(shape: GrownShape) -> Result<String, WalkError> {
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
pub(in super::super) fn check_coverage() -> Result<String, WalkError> {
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
pub(in super::super) fn check_sizes() -> Result<String, WalkError> {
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
