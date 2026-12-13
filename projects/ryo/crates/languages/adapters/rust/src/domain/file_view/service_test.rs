//! Unit tests for the `file_view` domain service.

use super::interface::ReadFile as _;
use super::types::{FileParts, RustFile, VisitScope};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ReadIndexes;
use crate::domain::relations::collections::relations::fixtures::contract::check;
use crate::domain::relations::collections::relations::function::item::FunctionItem;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::reading;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

use ryo_language::{ByteSlice, FileId, NO_SYMBOL, Symbol, Symbols};

/// Scenarios exercising the file reader.
#[derive(Clone, Copy)]
enum Scenario {
    /// Splits a `RustFile` and counts visited own elements.
    SplitAndVisit,
    /// File-local traversal may skip a slot present in the complete table.
    SparsePositions,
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
        name: CaseName("file_local_order_and_expanded_slot_coverage_are_distinct"),
        word: Word::Succeeds,
        input: || Scenario::SparsePositions,
        expect: Expect::Value("ordered"),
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
                shapes: &crate::rust_shapes(ryo_language::ElementReadsService, QuietKit),
                elements: &mut elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
                symbols: &mut symbols,
                model: &mut model,
            };
            let FileParts { tree, .. } = crate::fixtures::contracts::reader().split(&mut file);
            let count = crate::fixtures::contracts::reader()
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
        Scenario::SparsePositions => {
            use crate::fixtures::detached::{ScriptedElements, Traversal};
            let piece = crate::scripted_tree!(SourceFile {Name{Ident("x")}});
            let (elements, _, _) = table_of(&piece);
            let reader = crate::rust_reader(
                ScriptedElements(ryo_language::ElementReadsService, Traversal::Sparse(1)),
                QuietKit,
            );
            assert!(
                reader
                    .visited(&elements, VisitScope::OwnOnly)
                    .map(u32::from)
                    .eq([0, 2])
            );
            assert!(
                reader
                    .visited(&elements, VisitScope::WithExpansions)
                    .map(u32::from)
                    .eq([0, 1, 2])
            );
            "ordered"
        }
        Scenario::UnreadableSymbolBecomesNull => {
            let symbols = Symbols::default();
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &ryo_language::FrozenDictionary::default(),
            );
            let out_of_range = crate::fixtures::contracts::reader().cell(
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
