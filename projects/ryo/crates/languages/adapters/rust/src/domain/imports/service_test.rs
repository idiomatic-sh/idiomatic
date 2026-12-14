//! The `imports` service's cases, on trees written by hand: the leaves of a `use`, each by its text.

use crate::domain::imports::interface::ImportsServicePort;
use crate::domain::nodes::types::Node;
use ryo_language::{Position, Tree};

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::{end, kind, start};
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

/// The source of a `use`.
type Input = &'static str;
/// The text of each leaf, in source order.
type Value = &'static [&'static str];
type Failure = ();

/// The text of the element at `at`.
fn text(tree: &Tree<'_>, at: Position) -> &'static str {
    let (from, to) = (
        usize::try_from(u32::from(start(tree, at))).unwrap_or(0),
        usize::try_from(u32::from(end(tree, at))).unwrap_or(0),
    );
    let source: &[u8] = tree.source.into();
    Box::leak(
        String::from_utf8_lossy(source.get(from..to).unwrap_or_default())
            .into_owned()
            .into_boxed_str(),
    )
}

fn subject(service: &impl ImportsServicePort, source: Input) -> Result<Value, Failure> {
    let (elements, _symbols, _) =
        table_of(&tree_of(source).expect("a tree is written for the source"));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    };
    let root =
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .find(|at| kind(&tree, *at) == Kind::Node(Node::UseTree))
            .ok_or(())?;
    let found: Vec<&'static str> = service
        .leaves(tree, root)
        .map(|leaf| text(&tree, leaf))
        .collect();
    Ok(Box::leak(found.into_boxed_slice()))
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_group_has_a_leaf_for_each_name"),
        word: Word::Succeeds,
        input: || "use a::{b, c, d};",
        expect: Expect::Value(&["b", "c", "d"]),
    },
    Case {
        name: CaseName("a_plain_use_is_its_own_leaf"),
        word: Word::Succeeds,
        input: || "use a::b;",
        expect: Expect::Value(&["a::b"]),
    },
];

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::factory::file_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
        crate::domain::references::factory::new(
            crate::fixtures::contract::QuietKit,
            crate::factory::file_view(
                crate::fixtures::contract::QuietKit,
                ryo_language::ElementReadsService,
            ),
            ryo_language::ElementReadsService,
            ryo_language::CellsService,
            ryo_language::NamesService,
            crate::domain::scopes::service::ScopesService,
        ),
        ryo_language::NamesService,
    ));
}

/// Check the full name, local binding, order and source span for a qualified import.
fn check(service: &impl ImportsServicePort) {
    use super::types::Import;
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{
        ByteSlice, ByteSpan, Dictionaries as _, DictionaryFactory, FileId, FrozenDictionary,
        Intern as _, NameText, NodeId, Offset, StaticImportRow, Symbol, SymbolTable as _,
        SymbolTableService, TextBytes,
    };
    run(CASES, Word::Succeeds, |source| subject(service, source));
    nested_imports(service);
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
        Use { UseKw("use"), Whitespace(" "), UseTree {
            Path { Path { PathSegment { NameRef { Ident("a") } } }, Colon2("::"), PathSegment { NameRef { Ident("b") } } }
        }, Semicolon(";") }
    }));
    let file = FileId::from(0);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file,
    };
    let [qualified, local] = ["a::b", "b"].map(|name| {
        SymbolTableService.intern_derived(&mut symbols, tree.source, NameText::from(name))
    });
    let leaf = Position::from(4);
    assert_eq!(service.leaves(tree, leaf).collect::<Vec<_>>(), [leaf]);
    assert_eq!(
        service.import_of(&tree, &mut symbols, leaf),
        Some(Import {
            binding: local,
            target: qualified
        })
    );
    let mut words = DictionaryFactory::new(QuietKit).layer(&FrozenDictionary::default());
    let [target, binding] = ["a::b", "b"]
        .map(|text| Symbol::from(u32::from(words.intern(TextBytes::from(text.as_bytes())))));
    let input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    assert_eq!(
        service
            .static_import_rows(input, &mut words)
            .collect::<Vec<_>>(),
        [StaticImportRow {
            occurrence: NodeId::from(4),
            owner: NodeId::from(0),
            binding,
            target,
            file,
            span: ByteSpan {
                start: Offset::from(4),
                end: Offset::from(8)
            }
        }]
    );
}

/// A leading root belongs to every nested target. Renames affect only the local binding.
fn nested_imports(service: &impl ImportsServicePort) {
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{
        ByteSlice, ByteSpan, Dictionaries as _, DictionaryFactory, FileId, FrozenDictionary,
        Intern as _, NodeId, Offset, StaticImportRow, Symbol, TextBytes,
    };
    let (elements, mut symbols, source) = table_of(&crate::scripted_tree!(SourceFile {
        Use { UseKw("use"), Whitespace(" "), UseTree {
            Path { PathSegment { Colon2("::"), NameRef { Ident("pkg") } } },
            Colon2("::"), UseTreeList { LCurly("{"),
                UseTree {
                    Path { PathSegment { NameRef { Ident("io") } } },
                    Colon2("::"), UseTreeList { LCurly("{"),
                        UseTree { Path { PathSegment { NameRef { SelfKw("self") } } } },
                        Comma(","),
                        UseTree {
                            Path { PathSegment { NameRef { Ident("Write") } } }, Whitespace(" "),
                            Rename { AsKw("as"), Whitespace(" "), Name { Ident("Put") } }
                        },
                        Comma(","),
                        UseTree {
                            Path { PathSegment { NameRef { Ident("Read") } } }, Whitespace(" "),
                            Rename { AsKw("as"), Whitespace(" "), Underscore("_") }
                        },
                        RCurly("}")
                    }
                },
                Comma(","),
                UseTree { Path { PathSegment { NameRef { Ident("fmt") } } }, Colon2("::"), Star("*") },
                RCurly("}")
            }
        }, Semicolon(";") }
    }));
    assert_eq!(
        source,
        "use ::pkg::{io::{self,Write as Put,Read as _},fmt::*};"
    );
    let file = FileId::from(0);
    let input = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(source.as_bytes()),
            file,
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words = DictionaryFactory::new(QuietKit).layer(&FrozenDictionary::default());
    let mut word =
        |text: &str| Symbol::from(u32::from(words.intern(TextBytes::from(text.as_bytes()))));
    let expected = [
        (21, "io", "::pkg::io", 17, 21),
        (27, "Put", "::pkg::io::Write", 22, 34),
        (39, "_", "::pkg::io::Read", 35, 44),
        (51, "*", "::pkg::fmt::*", 46, 52),
    ]
    .map(|(leaf, binding, target, start, end)| StaticImportRow {
        occurrence: NodeId::from(leaf),
        owner: NodeId::from(0),
        binding: word(binding),
        target: word(target),
        file,
        span: ByteSpan {
            start: Offset::from(start),
            end: Offset::from(end),
        },
    });
    assert_eq!(
        service
            .static_import_rows(input, &mut words)
            .collect::<Vec<_>>(),
        expected
    );
}
