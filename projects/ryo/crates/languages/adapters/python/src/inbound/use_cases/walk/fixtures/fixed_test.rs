//! Fixed-name vocabulary checks: uniqueness, cross-file handle identity, and completeness across fixtures.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::token_links::constants::NEXT_TOKEN;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::{contract as walking, contracts};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellWord;
use ryo_language::Dictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Relation;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::schema::CheckedNames;
use ryo_language::author::types::FixedWord;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::fixed::interface::FixedServicePort as _;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Checks every declared fixed name is unique and non-empty.
fn checked<W>(walk: &W) -> String
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let names = walk.vocabulary().fixed.0;
    if names.is_empty() {
        return "no fixed names declared".to_owned();
    }
    match CheckedNames::try_from(names.as_slice()) {
        Ok(_checked_names) => String::new(),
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

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for FirstLinkVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = contracts::policies(QuietKit);
        let bound = contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        let mut sink = ColumnSink::default();
        let demand = walking::whole_demand(Relation::TokenLink);
        let answer = contracts::fill(
            &mut facts,
            Relation::TokenLink,
            &demand,
            self.words,
            &mut sink,
        );
        if matches!(answer, FactAnswer::Answered(_)) {
            self.cell = sink
                .columns
                .get(2_usize)
                .and_then(|col| col.first().copied());
        }
    }
}

/// Verifies `next-token` writes the exact same fixed cell in two different files even after clearing words.
fn same_cell<W>(walk: &W) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
    );
    let mut words = match walking::walk_words(walk) {
        Ok(words) => words,
        Err(error) => return Ok(format!("walk_words failed: {error}")),
    };
    let mut cells = Vec::new();
    for source in ["a = 1\n", "import os\nprint(os.name, [1, 2])\n"] {
        Dictionaries::clear(&ryo_provider_fixtures::dictionaries(QuietKit), &mut words);
        let _own = Dictionaries::intern(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &mut words,
            TextBytes::from(source.as_bytes()),
        );
        let mut visitor = FirstLinkVisitor {
            worker: walk,
            words: &mut words,
            cell: None,
        };
        walking::walked_with(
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
        ryo_language::connection::concepts::fixed::factory::new(QuietKit)
            .fixed(&walk.vocabulary().fixed, handle),
    )));
    if first != expected {
        return Ok(format!(
            "cell {first:?} did not match fixed handle {expected:?}"
        ));
    }
    let text_id = TextId::from(u32::try_from(u64::from(first)).unwrap_or(u32::MAX));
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

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for AllRelationsVisitor<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = contracts::policies(QuietKit);
        let bound = contracts::bind(&policies, self.worker);
        let mut facts = bound.open(file.model);
        for relation in ryo_provider_fixtures::catalog(QuietKit).all() {
            let demand = walking::whole_demand(*relation);
            let mut sink = ColumnSink::default();
            let _unused = contracts::fill(&mut facts, *relation, &demand, self.words, &mut sink);
        }
    }
}

/// Verifies every fixed text written across all fixture sources was declared in `vocabulary().fixed`.
fn declared() -> Result<String, WalkError> {
    let walk = contracts::walk();
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
    );
    let mut words = match walking::walk_words(&walk) {
        Ok(words) => words,
        Err(error) => return Ok(format!("walk_words failed: {error}")),
    };
    for (_path, bytes) in crate::outbound::syntax::fixtures::library::fixture_sources()
        .map_err(|_unread| WalkError::Library)?
    {
        Dictionaries::clear(&ryo_provider_fixtures::dictionaries(QuietKit), &mut words);
        let mut visitor = AllRelationsVisitor {
            worker: &walk,
            words: &mut words,
        };
        walking::walked_with(
            &walk,
            "input.py",
            &bytes,
            &mut table,
            &mut scratch,
            &mut visitor,
        )?;
    }
    let held = &scratch.as_mut().file.model.words.get_mut().fixed.held;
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

#[derive(Clone, Copy, Debug)]
enum Given {
    /// Fixed names uniqueness and non-emptiness.
    Checked,
    /// Fixed words reuse one cell across files.
    SameCell,
    /// Every fixed word written across fixtures is declared.
    Declared,
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_fixed_name_is_unique_and_non_empty"),
        word: Word::Succeeds,
        input: || Given::Checked,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("fixed_words_share_one_cell_across_files"),
        word: Word::Succeeds,
        input: || Given::SameCell,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_fixed_word_written_is_declared"),
        word: Word::Succeeds,
        input: || Given::Declared,
        expect: Expect::Value(String::new()),
    },
];
fn subject(asked: Input) -> Result<Value, Failure> {
    let walk = contracts::walk();
    match asked {
        Given::Checked => Ok(checked(&walk)),
        Given::SameCell => same_cell(&walk),
        Given::Declared => declared(),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
