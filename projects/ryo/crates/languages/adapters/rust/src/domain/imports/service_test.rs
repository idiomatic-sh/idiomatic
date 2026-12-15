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
    let service = super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::file_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::CellsService,
        ),
        crate::domain::references::factory::new(
            crate::fixtures::contract::QuietKit,
            crate::fixtures::contracts::file_view(
                crate::fixtures::contract::QuietKit,
                ryo_language::testing::dictionaries::factory::new(
                    crate::fixtures::contract::QuietKit,
                ),
                ryo_language::ElementReadsService,
            ),
            ryo_language::ElementReadsService,
            ryo_language::CellsService,
            ryo_language::NamesService,
            crate::domain::scopes::factory::new(
                crate::fixtures::contract::QuietKit,
                ryo_language::CellsService,
            ),
        ),
        ryo_language::NamesService,
    );
    check(&service);
    run(CASES, Word::Succeeds, |source| subject(&service, source));
}

/// Check the full name, local binding, order and source span for a qualified import.
fn check(service: &impl ImportsServicePort) {
    use super::types::Import;
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{
        ByteSlice, ByteSpan, Dictionaries as _, FileId, FrozenDictionary, NameText, NodeId, Offset,
        StaticImportRow, Symbol, SymbolTable as _, SymbolTableService, TextBytes, TextLookup,
    };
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
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let mut input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let first = service
        .static_import_rows((&mut input).into(), &mut words)
        .collect::<Vec<_>>();
    let [target, binding] = ["a::b", "b"].map(|text| {
        let TextLookup::Found(id) =
            ryo_language::Lookup::find(&dictionaries, &words, TextBytes::from(text.as_bytes()))
        else {
            panic!("missing import spelling {text}")
        };
        Symbol::from(u32::from(id))
    });
    let expected = [StaticImportRow {
        occurrence: NodeId::from(4),
        owner: NodeId::from(0),
        binding,
        target,
        file,
        span: ByteSpan {
            start: Offset::from(4),
            end: Offset::from(8),
        },
    }];
    assert_eq!(first, expected);
    assert_eq!(
        service
            .static_import_rows(input, &mut words)
            .collect::<Vec<_>>(),
        expected
    );
}

/// A leading root belongs to every nested target. Renames affect only the local binding.
fn nested_imports(service: &impl ImportsServicePort) {
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{
        ByteSlice, ByteSpan, Dictionaries as _, FileId, FrozenDictionary, NodeId, Offset, Symbol,
        TextId,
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
                UseTree { Path { PathSegment { NameRef { Ident("r#fmt") } } }, Colon2("::"), Star("*") },
                RCurly("}")
            }
        }, Semicolon(";") }
    }));
    assert_eq!(
        source,
        "use ::pkg::{io::{self,Write as Put,Read as _},r#fmt::*};"
    );
    let file = FileId::from(0);
    let mut input = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(source.as_bytes()),
            file,
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let before = u64::from(ryo_language::TextCount::from(&words));
    let rows = service
        .static_import_rows((&mut input).into(), &mut words)
        .collect::<Vec<_>>();
    let expected = [
        (21, "io", "::pkg::io", 17, 21),
        (27, "Put", "::pkg::io::Write", 22, 34),
        (39, "_", "::pkg::io::Read", 35, 44),
        (51, "*", "::pkg::r#fmt::*", 46, 54),
    ];
    assert_eq!(rows.len(), expected.len());
    // Four distinct bindings and four distinct targets must be the only new entries.
    assert_eq!(u64::from(ryo_language::TextCount::from(&words)), before + 8);
    let spelling = |symbol: Symbol| {
        <&[u8]>::from(ryo_language::TextBytes::from(
            &words[TextId::from(u32::from(symbol))],
        ))
    };
    for (row, (leaf, binding, target, start, end)) in rows.iter().zip(expected) {
        assert_eq!(row.occurrence, NodeId::from(leaf));
        assert_eq!(row.owner, NodeId::from(0));
        assert_eq!(row.file, file);
        assert_eq!(
            row.span,
            ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end)
            }
        );
        assert_eq!(spelling(row.binding), binding.as_bytes());
        assert_eq!(spelling(row.target), target.as_bytes());
    }
    assert_eq!(
        service
            .static_import_rows(input, &mut words)
            .collect::<Vec<_>>(),
        rows
    );
    assert_eq!(u64::from(ryo_language::TextCount::from(&words)), before + 8);
}
