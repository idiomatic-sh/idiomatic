//! Unit tests for the `attribute_paths` domain service.
use super::interface::AttributePathsServicePort;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::{cases, scripted_tree};
use ryo_language::FileId;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

/// Scenarios exercising `AttributePathsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Reads written attribute paths from a scripted tree with an attribute.
    AttributeMeta,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

/// Case table for `attribute_paths`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reads_attribute_meta_path_name"),
    word: Word::Succeeds,
    input: || Scenario::AttributeMeta,
    expect: Expect::Value("inline"),
}];

/// Extracts attribute meta path names from `tree`.
fn collect_attr_names(
    service: &impl AttributePathsServicePort,
    tree: &Tree<'_>,
    symbols: &mut Symbols,
) -> Vec<String> {
    let paths = service;
    let mut names = Vec::new();
    for pos in ryo_language::author::concepts::element_reads::factory::new(QuietKit)
        .positions(tree.elements)
    {
        for path in paths.written_paths(tree, pos) {
            let sym = paths.path_name(tree, symbols, path);
            if let SymbolText::Text(name) =
                crate::lib_test::wiring::table(QuietKit).text_of(symbols, tree.source, sym)
            {
                names.push(<&str>::from(name).to_owned());
            }
        }
    }
    names
}

/// Runs one `attribute_paths` test scenario.
fn subject(service: &impl AttributePathsServicePort, scenario: Input) -> Value {
    match scenario {
        Scenario::AttributeMeta => {
            let piece = scripted_tree!(SourceFile {
                Fn {
                    Attr {
                        Pound("#"),
                        LBrack("["),
                        PathMeta {
                            Path {
                                PathSegment {
                                    NameRef {
                                        Ident("inline")
                                    }
                                }
                            }
                        },
                        RBrack("]")
                    },
                    Whitespace(" "),
                    FnKw("fn"),
                    Whitespace(" "),
                    Name {
                        Ident("f")
                    },
                    ParamList {
                        LParen("("),
                        RParen(")")
                    },
                    Whitespace(" "),
                    BlockExpr {
                        StmtList {
                            LCurly("{"),
                            RCurly("}")
                        }
                    }
                }
            });
            let (elements, mut symbols, text) =
                crate::outbound::syntax::fixtures::script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let names = collect_attr_names(service, &tree, &mut symbols);
            Box::leak(names.join(",").into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::attribute_paths(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
fn check(service: &impl AttributePathsServicePort) {
    assert_eq!(subject(service, Scenario::AttributeMeta), "inline");
}
