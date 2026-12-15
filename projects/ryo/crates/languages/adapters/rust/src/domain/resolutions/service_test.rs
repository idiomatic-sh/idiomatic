//! Unit tests for the `resolutions` domain service.
use super::interface::ResolutionsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service as syntax;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::{
    ByteSlice, ByteSpan, CellsService, Dictionaries, ElementReads as _, ElementReadsService,
    FileId, FrozenDictionary, NameText, NamesService, NodeId, Offset, Position, ResolvesRow,
    Symbol, SymbolTable as _, SymbolTableService, TextBytes, Tree,
};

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

            let resolved = ElementReadsService
                .positions(&elements)
                .find(|at| syntax::kind(&tree, *at) == Kind::Node(Node::PathType))
                .and_then(|at| {
                    let sym = resolutions.plain_type_name(&tree, at)?;
                    let def = resolutions.binding_of(&tree, at, sym)?;
                    Some(syntax::kind(&tree, def) == Kind::Node(Node::Struct))
                })
                .unwrap_or(false);
            if resolved { "resolved" } else { "unresolved" }
        }
    }
}

#[test]
fn succeeds() {
    let service = super::factory::new(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ElementReadsService,
        ),
        ElementReadsService,
        CellsService,
        crate::domain::references::factory::new(
            QuietKit,
            crate::fixtures::contracts::file_view(
                QuietKit,
                ryo_language::testing::dictionaries::factory::new(QuietKit),
                ElementReadsService,
            ),
            ElementReadsService,
            CellsService,
            NamesService,
            crate::domain::scopes::factory::new(QuietKit, CellsService),
        ),
        DeclarationsService,
    );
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
    let symbol = SymbolTableService.intern_derived(&mut symbols, tree.source, NameText::from("S"));
    let at = Position::from(16);
    assert_eq!(service.plain_type_name(&tree, at), Some(symbol));
    assert_eq!(service.plain_type_name(&tree, Position::from(22)), None);
    assert_eq!(
        service.binding_of(&tree, at, symbol),
        Some(Position::from(1))
    );
    assert_eq!(service.holder(&tree, at), NodeId::from(8));
    let mut words = ryo_language::testing::dictionaries::factory::new(QuietKit)
        .layer(&FrozenDictionary::default());
    let name = Symbol::from(u32::from(Dictionaries::intern(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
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
