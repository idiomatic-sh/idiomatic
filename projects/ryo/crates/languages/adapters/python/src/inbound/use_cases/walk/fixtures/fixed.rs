//! Fixed-name vocabulary checks: uniqueness, cross-file handle identity, and completeness across fixtures.

use super::super::use_case::PythonWalkScratch;
use crate::domain::token_links::constants::NEXT_TOKEN;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{walk_words, walked_with, whole_demand};
use crate::outbound::syntax::fixtures::library::fixture_sources;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    Catalog as _, CatalogService, CellWord, CheckedNames, Connection as _, ConnectionService,
    Dictionary, FactAnswer, FactSource as _, FixedWord, Relation, TextBytes, WalkError,
};

/// Checks every declared fixed name is unique and non-empty.
pub(in super::super) fn checked<W>(walk: &W) -> String
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let names = walk.vocabulary().fixed.0;
    if names.is_empty() {
        return "no fixed names declared".to_owned();
    }
    match CheckedNames::try_from(names.as_slice()) {
        Ok(_) => String::new(),
        Err(error) => format!("fixed names rejected: {error}"),
    }
}

/// Visitor filling `TokenLink` to observe the cell written for `next-token`.
struct FirstLinkVisitor<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Shared words layer.
    words: &'a mut Dictionary,
    /// Captured first link kind cell.
    cell: Option<CellWord>,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for FirstLinkVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut sink = ColumnSink::default();
        let demand = whole_demand(Relation::TokenLink);
        let answer = facts.fill(Relation::TokenLink, &demand, self.words, &mut sink);
        if matches!(answer, FactAnswer::Answered(_)) {
            self.cell = sink
                .columns
                .get(2_usize)
                .and_then(|col| col.first().copied());
        }
    }
}

/// Verifies `next-token` writes the exact same fixed cell in two different files even after clearing words.
pub(in super::super) fn same_cell<W>(walk: &W) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        W::Scratch::default(),
    );
    let mut words = match walk_words(walk) {
        Ok(words) => words,
        Err(error) => return Ok(format!("walk_words failed: {error}")),
    };
    let mut cells = Vec::new();
    for source in ["a = 1\n", "import os\nprint(os.name, [1, 2])\n"] {
        ryo_language::Dictionaries::clear(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut words,
        );
        let _own = ryo_language::Dictionaries::intern(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut words,
            TextBytes::from(source.as_bytes()),
        );
        let mut visitor = FirstLinkVisitor {
            worker: walk,
            words: &mut words,
            cell: None,
        };
        walked_with(
            walk,
            "input.py",
            source.as_bytes(),
            &mut table,
            &mut scratch,
            &mut visitor,
        )?;
        cells.push(visitor.cell);
    }
    let Some(first) = cells[0] else {
        return Ok("first file produced no token link".to_owned());
    };
    let Some(second) = cells[1] else {
        return Ok("second file produced no token link".to_owned());
    };
    if first != second {
        return Ok(format!(
            "cells differ across files: {first:?} vs {second:?}"
        ));
    }
    let place = walk
        .vocabulary()
        .fixed
        .0
        .iter()
        .position(|name| <&str>::from(*name) == NEXT_TOKEN);
    let Some(at) = place else {
        return Ok("NEXT_TOKEN not in vocabulary".to_owned());
    };
    let handle = FixedWord::from(u32::try_from(at).unwrap_or(u32::MAX));
    let expected = CellWord::from(u64::from(u32::from(
        ConnectionService.fixed(&walk.vocabulary().fixed, handle),
    )));
    if first != expected {
        return Ok(format!(
            "cell {first:?} did not match fixed handle {expected:?}"
        ));
    }
    let text_id = ryo_language::TextId::from(u32::try_from(u64::from(first)).unwrap_or(u32::MAX));
    let text = <&[u8]>::from(TextBytes::from(&words[text_id]));
    if text != NEXT_TOKEN.as_bytes() {
        return Ok(format!("unexpected fixed text: {text:?}"));
    }
    Ok(String::new())
}

/// Visitor filling every catalog relation on a walked file.
struct AllRelationsVisitor<'a, W> {
    /// Worker whose parsed model is being exercised.
    worker: &'a W,
    /// Shared words layer.
    words: &'a mut Dictionary,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for AllRelationsVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        for relation in CatalogService.all() {
            let demand = whole_demand(*relation);
            let mut sink = ColumnSink::default();
            let _unused = facts.fill(*relation, &demand, self.words, &mut sink);
        }
    }
}

/// Verifies every fixed text written across all fixture sources was declared in `vocabulary().fixed`.
pub(in super::super) fn declared() -> Result<String, WalkError> {
    let walk = python_walk();
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        PythonWalkScratch::default(),
    );
    let mut words = match walk_words(&walk) {
        Ok(words) => words,
        Err(error) => return Ok(format!("walk_words failed: {error}")),
    };
    for (_path, bytes) in fixture_sources().map_err(|_unread| WalkError::Library)? {
        ryo_language::Dictionaries::clear(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut words,
        );
        let mut visitor = AllRelationsVisitor {
            worker: &walk,
            words: &mut words,
        };
        walked_with(
            &walk,
            "input.py",
            &bytes,
            &mut table,
            &mut scratch,
            &mut visitor,
        )?;
    }
    let held = &scratch.file.model.words.get_mut().fixed.held;
    let mut undeclared: Vec<&str> = held
        .iter()
        .filter_map(|(place, handle)| handle.is_none().then_some(<&str>::from(place.0)))
        .collect();
    undeclared.sort_unstable();
    if undeclared.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!("undeclared fixed words: {undeclared:?}"))
    }
}
