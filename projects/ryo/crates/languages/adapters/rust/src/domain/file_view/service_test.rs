//! Unit tests for the `file_view` domain service.
use super::interface::{FileViewServicePort, RelationScopeServicePort as _};
use super::types::{FileParts, RustFile, VisitScope};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::ReadIndexes;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

/// Scenarios exercising `FileViewService`.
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
    let view = crate::fixtures::contracts::file_view(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
    );
    match scenario {
        Scenario::SplitAndVisit => {
            let piece = trees::tree_of("fn f() {}")
                .unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (mut elements, mut symbols, text) = script::table_of(&piece);
            let mut model = ReadIndexes::default();
            let mut file = RustFile {
                elements: &mut elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
                symbols: &mut symbols,
                model: &mut model,
            };
            let FileParts { tree, .. } = view.split(&mut file);
            let count = view.visited(tree.elements, VisitScope::OwnOnly).count();
            if count > 0 { "nonempty" } else { "empty" }
        }
        Scenario::UnreadableSymbolBecomesNull => {
            let symbols = Symbols::default();
            let mut words = Dictionaries::layer(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &FrozenDictionary::default(),
            );
            let out_of_range = view.cell(
                Symbol::from(42_u32),
                &symbols,
                ByteSlice::from(&b"fn f() {}"[..]),
                &mut words,
            );
            if out_of_range == Symbol::NO_SYMBOL {
                "null"
            } else {
                "leaked"
            }
        }
    }
}

/// The same file identity and traversal order must survive a measured relation borrow.
fn check(service: &impl FileViewServicePort) {
    let piece = crate::scripted_tree!(SourceFile { Ident("hello") });
    let (mut elements, mut symbols, text) = script::table_of(&piece);
    let mut model = ReadIndexes::default();
    let mut file = RustFile {
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(9_u32),
        symbols: &mut symbols,
        model: &mut model,
    };
    assert_eq!(service.split(&mut file).tree.file, FileId::from(9_u32));
    let mut scope = service.fill_relation(&mut file);
    let parts = scope.parts_mut();
    assert_eq!(parts.tree.file, FileId::from(9_u32));
    assert_eq!(
        service
            .visited(parts.tree.elements, VisitScope::OwnOnly)
            .map(u32::from)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let name = ElementReads::text_at(
        &ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        parts.tree.elements,
        Position::from(1_u32),
    );
    let derived = service.intern_derived(parts.symbols, parts.tree.source, NameText::from("hello"));
    assert_eq!(
        service.text_of(parts.symbols, parts.tree.source, derived),
        SymbolText::Text(NameText::from("hello"))
    );
    let cell = service.cell(name, parts.symbols, parts.tree.source, &mut words);
    assert_ne!(cell, Symbol::NO_SYMBOL);
    assert_eq!(
        service.cell(derived, parts.symbols, parts.tree.source, &mut words),
        cell
    );
    assert_eq!(
        service.cell(
            Symbol::from(42_u32),
            parts.symbols,
            parts.tree.source,
            &mut words
        ),
        Symbol::NO_SYMBOL
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        crate::lib_test::wiring::table(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
