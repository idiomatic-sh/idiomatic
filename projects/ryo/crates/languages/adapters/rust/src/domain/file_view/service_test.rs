//! Unit tests for the `file_view` domain service.

use super::interface::{FileCell, FileView as _, ReadFile};
use super::service::FileViewService;
use super::types::{FileParts, RustFile, VisitScope};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ReadIndexes;
use crate::domain::relations::collections::relations::fixtures::contract::check;
use crate::domain::relations::collections::relations::function::item::FunctionItem;
use crate::fixtures::contract::{Collect, QuietKit};
use crate::fixtures::reading::reading;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::ElementReadsService;
use ryo_language::{ByteSlice, FileId, NO_SYMBOL, Symbol, Symbols};
use ryo_language::{Dictionary, Elements, KindBits, Position, Relation};
use std::cell::Cell;

/// Scenarios exercising `ElementReadsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Splits a `RustFile` and counts visited own elements.
    SplitAndVisit,
    /// Maps an out-of-range file-local symbol id to `NO_SYMBOL` instead of leaking into dictionary space.
    UnreadableSymbolBecomesNull,
}

/// Case table for `file_view`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("splits_file_and_visits_own_elements"),
        word: Word::Succeeds,
        input: || Scenario::SplitAndVisit,
        expect: Expect::Value("nonempty"),
    },
    Case {
        name: CaseName("unreadable_symbol_maps_to_no_symbol"),
        word: Word::Succeeds,
        input: || Scenario::UnreadableSymbolBecomesNull,
        expect: Expect::Value("null"),
    },
];

/// Runs one `file_view` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::SplitAndVisit => {
            let piece =
                tree_of("fn f() {}").unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (mut elements, mut symbols, text) = table_of(&piece);
            let mut model = ReadIndexes::default();
            let mut file = RustFile {
                shapes: &crate::rust_shapes(QuietKit),
                elements: &mut elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
                symbols: &mut symbols,
                model: &mut model,
            };
            let FileParts { tree, .. } = ElementReadsService.split(&mut file);
            let count = ElementReadsService
                .visited(tree.elements, VisitScope::OwnOnly)
                .count();
            let result = reading::<FunctionItem>("fn f() {}");
            check::<FunctionItem>(
                &result.answer,
                result.columns,
                result.rows,
                ryo_language::Count::from(1_usize),
            );
            if count > 0 { "nonempty" } else { "empty" }
        }
        Scenario::UnreadableSymbolBecomesNull => {
            let symbols = Symbols::default();
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &ryo_language::FrozenDictionary::default(),
            );
            let out_of_range = ElementReadsService.cell(
                Symbol::from(42_u32),
                &symbols,
                ByteSlice::from(&b"fn f() {}"[..]),
                &mut words,
            );
            if out_of_range == NO_SYMBOL {
                "null"
            } else {
                "leaked"
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Records visits and conversions independently of the dispatcher's instrumentation.
struct TracedReader<'a> {
    /// Calls to the selected traversal.
    visits: &'a Cell<usize>,
    /// Calls to the selected cell conversion.
    conversions: &'a Cell<usize>,
}

impl ReadFile for TracedReader<'_> {
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a> {
        ElementReadsService.split(file)
    }

    fn element_kind(&self, elements: &Elements, at: Position) -> KindBits {
        ElementReadsService.element_kind(elements, at)
    }

    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e {
        ElementReadsService.child_positions(elements, at)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        self.visits.set(self.visits.get() + 1);
        ElementReadsService.visited(elements, scope)
    }

    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> T
    where
        T: FileCell,
    {
        self.conversions.set(self.conversions.get() + 1);
        ElementReadsService.cell(value, symbols, source, words)
    }
}

#[test]
fn function_rows_use_the_selected_reader_after_splitting() {
    let visits = Cell::new(0);
    let conversions = Cell::new(0);
    let worker = FileViewService::new(
        TracedReader {
            visits: &visits,
            conversions: &conversions,
        },
        QuietKit,
    );
    let piece = tree_of("fn f() {}").unwrap_or_else(|| panic!("scripted function missing"));
    let (mut elements, mut symbols, text) = table_of(&piece);
    let mut file = RustFile {
        shapes: &crate::rust_shapes(QuietKit),
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut rows = Collect::default();
    worker.fill_relation::<FunctionItem>(&mut file, &mut words, &mut rows);
    assert_eq!(
        rows.by_relation.get(&Relation::Function).map(Vec::len),
        Some(1)
    );
    assert_eq!(visits.get(), 1);
    assert_eq!(conversions.get(), 1);
}
