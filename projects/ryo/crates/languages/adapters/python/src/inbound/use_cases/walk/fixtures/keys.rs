//! Keyed-fill equivalence checks against whole fills.

use super::super::use_case::PythonWalkScratch;
use crate::fixtures::contract::ColumnSink;
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{declared_keys, walk_words, walked_with, whole_demand};
use crate::outbound::syntax::fixtures::library::fixture_sources;
use ryo_language::{
    Catalog as _, CatalogService, CellWord, ColumnNumber, Demand, Dictionary, FactAnswer,
    FactSource, FileFacts, FileTree, FileVisit, FillExtent, Relation, WalkError, clear,
};

/// Mode of a keyed-fill equivalence check.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum KeyCheck {
    /// Every declared key column of `relation` matches whole fill across fixtures.
    Relation(Relation),
    /// Filling an undeclared key column falls back cleanly to whole fill.
    Undeclared,
}

/// Converts column-major cells into sorted row tuples of raw words.
fn rows_of(raw: &ColumnSink) -> Vec<Vec<u64>> {
    let row_count = raw.columns.first().map_or(0_usize, Vec::len);
    let mut rows: Vec<Vec<u64>> = (0..row_count)
        .map(|row| {
            raw.columns
                .iter()
                .map(|col| col.get(row).copied().map_or(0_u64, u64::from))
                .collect()
        })
        .collect();
    rows.sort_unstable();
    rows
}

/// Builds a keyed `Demand` asking for all columns matching `(col_idx, key)`.
fn key_demand(col_idx: usize, key: u64) -> Demand {
    Demand::Key {
        column: ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX)),
        key: CellWord::from(key),
    }
}

/// Visitor comparing keyed fills against whole fills on one walked file.
struct KeyChecker<'a> {
    /// Fixture path for diagnostics.
    path: &'a str,
    /// Check mode.
    asked: KeyCheck,
    /// Shared words dictionary.
    words: &'a mut Dictionary,
    /// Accumulated mismatch messages.
    faults: &'a mut Vec<String>,
}

impl FileVisit for KeyChecker<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        match self.asked {
            KeyCheck::Relation(relation) => {
                let mut whole = ColumnSink::default();
                let demand = whole_demand(relation);
                let answer = file.facts.fill(relation, &demand, self.words, &mut whole);
                if matches!(answer, FactAnswer::Refused(_)) {
                    return;
                }
                let expected = rows_of(&whole);
                for (column, place, _) in declared_keys(relation) {
                    let mut distinct: Vec<u64> = whole
                        .columns
                        .get(place)
                        .map(|col| col.iter().copied().map(u64::from).collect())
                        .unwrap_or_default();
                    distinct.sort_unstable();
                    distinct.dedup();
                    let mut combined: Vec<Vec<u64>> = Vec::new();
                    for key in distinct {
                        let mut by_key = ColumnSink::default();
                        let kd = key_demand(place, key);
                        let _unused = file.facts.fill(relation, &kd, self.words, &mut by_key);
                        combined.extend(rows_of(&by_key));
                    }
                    combined.sort_unstable();
                    if combined != expected {
                        self.faults.push(format!(
                            "{}: {column:?} keyed rows ({}) != whole ({})",
                            self.path,
                            combined.len(),
                            expected.len()
                        ));
                    }
                }
            }
            KeyCheck::Undeclared => {
                let mut whole = ColumnSink::default();
                let demand = whole_demand(Relation::TokenLink);
                let _unused = file
                    .facts
                    .fill(Relation::TokenLink, &demand, self.words, &mut whole);
                let key = whole
                    .columns
                    .get(2_usize)
                    .and_then(|col| col.first().copied())
                    .map_or(0_u64, u64::from);
                let mut by_key = ColumnSink::default();
                let kd = key_demand(2_usize, key);
                let told = file
                    .facts
                    .fill(Relation::TokenLink, &kd, self.words, &mut by_key);
                let ok_extent = matches!(
                    told,
                    FactAnswer::Answered(FillExtent::Whole) | FactAnswer::Partial(_)
                );
                if !ok_extent || rows_of(&by_key) != rows_of(&whole) {
                    self.faults.push(format!(
                        "{}: undeclared key answered {told:?} or row mismatch",
                        self.path
                    ));
                }
            }
        }
    }
}

/// Runs keyed-fill equivalence checks across a representative fixture slice.
pub(in super::super) fn check_keys(asked: KeyCheck) -> Result<String, WalkError> {
    let walk = python_walk();
    let (mut table, mut scratch) = (FileTree::default(), PythonWalkScratch::default());
    let mut words = match walk_words(&walk) {
        Ok(words) => words,
        Err(_error) => return Err(WalkError::Library),
    };
    let mut faults = Vec::new();
    let all = CatalogService.all();
    for (path, bytes) in fixture_sources()
        .map_err(|_unread| WalkError::Library)?
        .into_iter()
        .take(60_usize)
    {
        clear(&mut words);
        let mut checker = KeyChecker {
            path: &path,
            asked,
            words: &mut words,
            faults: &mut faults,
        };
        walked_with(
            &walk,
            "input.py",
            &bytes,
            all,
            &mut table,
            &mut scratch,
            &mut checker,
        )?;
    }
    Ok(faults.join("\n"))
}
