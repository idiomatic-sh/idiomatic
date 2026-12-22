//! The `imports` service's cases, on trees written by hand: the leaves of a `use`, each by its text.
use super::types::{Import, LeafImport};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::imports::interface::ImportsServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as _;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as _;
use ryo_language::LookupServicePort as Lookup;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::StaticImportRow;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextCount;
use ryo_language::TextId;
use ryo_language::TextLookup;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

/// The source of a `use`.
type Input = &'static str;
/// The text of each leaf, in source order.
type Value = &'static [&'static str];
type Failure = ();

/// The text of the element at `at`.
fn text(tree: &RustTree<'_>, at: Position) -> &'static str {
    let (from, to) = (
        usize::try_from(u32::from(
            crate::fixtures::contracts::navigation(QuietKit).start(tree, at),
        ))
        .unwrap_or(0),
        usize::try_from(u32::from(
            crate::fixtures::contracts::navigation(QuietKit).end(tree, at),
        ))
        .unwrap_or(0),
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
        script::table_of(&trees::tree_of(source).expect("a tree is written for the source"));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    let root = Columns::positions(
        &crate::fixtures::contracts::columns(QuietKit),
        tree.elements,
    )
    .find(|at| {
        crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
            == Kind::Node(Node::UseTree)
    })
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
    let service = crate::fixtures::contracts::imports(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |source| subject(&service, source));
}

/// Check the full name, local binding, order and source span for a qualified import.
fn check(service: &impl ImportsServicePort) {
    nested_imports(service);
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
        Use { UseKw("use"), Whitespace(" "), UseTree {
            Path { Path { PathSegment { NameRef { Ident("a") } } }, Colon2("::"), PathSegment { NameRef { Ident("b") } } }
        }, Semicolon(";") }
    }));
    let file = FileId::from(0);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(source.as_bytes()),
        file,
    };
    let leaf = Position::from(2);
    assert_eq!(service.leaves(tree, leaf).collect::<Vec<_>>(), [leaf]);
    let LeafImport::Bound(Import { binding, target }) =
        service.import_of(&tree, &mut symbols, leaf)
    else {
        panic!("qualified import")
    };
    let names = crate::domain::spelling::factory::new(QuietKit);
    assert_eq!(
        names.text_of(&symbols, tree.source, binding),
        SymbolText::Text(NameText::from("b"))
    );
    assert_eq!(
        names.text_of(&symbols, tree.source, target),
        SymbolText::Text(NameText::from("a::b"))
    );
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let mut input = FileParts {
        tree,
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let first = service
        .static_import_rows((&mut input).into(), &mut words)
        .collect::<Vec<_>>();
    let [target_word, binding_word] = ["a::b", "b"].map(|text| {
        let TextLookup::Found(id) =
            Lookup::find(&dictionaries, &words, TextBytes::from(text.as_bytes()))
        else {
            panic!("missing import spelling {text}")
        };
        Symbol::from(u32::from(id))
    });
    let expected = [StaticImportRow {
        occurrence: NodeId::from(2),
        owner: NodeId::from(0),
        binding: binding_word,
        target: target_word,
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
    let (elements, mut symbols, source) = script::table_of(&crate::scripted_tree!(SourceFile {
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
        tree: RustTree {
            elements: elements.as_ref(),
            source: ByteSlice::from(source.as_bytes()),
            file,
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let before = u64::from(TextCount::from(&words));
    let rows = service
        .static_import_rows((&mut input).into(), &mut words)
        .collect::<Vec<_>>();
    let expected = [
        (12, "io", "::pkg::io", 17, 21),
        (16, "Put", "::pkg::io::Write", 22, 34),
        (22, "_", "::pkg::io::Read", 35, 44),
        (27, "*", "::pkg::r#fmt::*", 46, 54),
    ];
    assert_eq!(rows.len(), expected.len());
    // Four distinct bindings and four distinct targets must be the only new entries.
    assert_eq!(u64::from(TextCount::from(&words)), before + 8);
    let spelling =
        |symbol: Symbol| <&[u8]>::from(TextBytes::from(&words[TextId::from(u32::from(symbol))]));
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
    assert_eq!(u64::from(TextCount::from(&words)), before + 8);
}
