//! Unit tests for the `resolutions` domain service.
use super::interface::ResolutionsServicePort;
use super::types::{LexicalBinding, PlainTypeName};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::ResolvesRow;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::types::ByteSlice;

/// Scenarios exercising `ResolutionsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Resolves a plain type reference to a struct declared in the same file.
    PlainStructType,
}

/// Case table for `resolutions`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("resolves_plain_type_name_to_enclosing_file_struct"),
    word: Word::Succeeds,
    input: || Scenario::PlainStructType,
    expect: Expect::Value("resolved"),
}];

/// Runs one `resolutions` test scenario.
fn subject(resolutions: &impl ResolutionsServicePort, scenario: Input) -> Value {
    match scenario {
        Scenario::PlainStructType => {
            let piece = crate::scripted_tree!(SourceFile {
                Struct {
                    StructKw("struct"),
                    Whitespace(" "),
                    Name { Ident("S") },
                    Semicolon(";")
                },
                Whitespace(" "),
                TypeAlias {
                    TypeKw("type"),
                    Whitespace(" "),
                    Name { Ident("A") },
                    Whitespace(" "),
                    Eq("="),
                    Whitespace(" "),
                    PathType { Path { PathSegment { NameRef { Ident("S") } } } },
                    Semicolon(";")
                }
            });
            let (elements, _symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };

            let resolved = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|at| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
                        == Kind::Node(Node::PathType)
                })
                .and_then(|at| {
                    let sym = Option::from(resolutions.plain_type_name(&tree, at))?;
                    let def = Option::from(resolutions.binding_of(&tree, at, sym))?;
                    Some(
                        crate::fixtures::contracts::navigation(QuietKit).kind(&tree, def)
                            == Kind::Node(Node::Struct),
                    )
                })
                .unwrap_or(false);
            if resolved { "resolved" } else { "unresolved" }
        }
    }
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::resolutions(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// The inner path of a qualified type is never a plain type of its own.
fn check(service: &impl ResolutionsServicePort) {
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Struct { StructKw("struct"), Whitespace(" "), Name { Ident("S") }, Semicolon(";") },
        Whitespace(" "),
        TypeAlias { TypeKw("type"), Whitespace(" "), Name { Ident("A") }, Whitespace(" "), Eq("="), Whitespace(" "),
            PathType { Path { PathSegment { NameRef { Ident("S") } } } }, Semicolon(";") },
        PathType { Path { Path { PathSegment { NameRef { Ident("m") } } }, Colon2("::"), PathSegment { NameRef { Ident("S") } } } }
    }));
    let file = FileId::from(0);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file,
    };
    let symbol = crate::lib_test::wiring::table(QuietKit).intern_derived(
        &mut symbols,
        tree.source,
        NameText::from("S"),
    );
    let at = Position::from(16);
    assert_eq!(
        service.plain_type_name(&tree, at),
        PlainTypeName::Plain(symbol)
    );
    assert_eq!(
        service.plain_type_name(&tree, Position::from(22)),
        PlainTypeName::Absent
    );
    assert_eq!(
        service.binding_of(&tree, at, symbol),
        LexicalBinding::Bound(Position::from(1))
    );
    assert_eq!(service.holder(&tree, at), NodeId::from(8));
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    let name = Symbol::from(u32::from(Dictionaries::intern(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &mut words,
        TextBytes::from("S".as_bytes()),
    )));
    let input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    assert_eq!(
        service.resolves_rows(input, &mut words).collect::<Vec<_>>(),
        [ResolvesRow {
            occurrence: NodeId::from(16),
            owner: NodeId::from(8),
            definition: NodeId::from(1),
            name,
            file,
            span: ByteSpan {
                start: Offset::from(19),
                end: Offset::from(20)
            }
        }]
    );
}
