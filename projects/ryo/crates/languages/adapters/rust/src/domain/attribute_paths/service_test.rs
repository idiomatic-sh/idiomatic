//! Unit tests for the `attribute_paths` domain service.

use super::interface::AttributePathsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::scripted_tree;
use ryo_language::{
    ByteSlice, ElementReads as _, ElementReadsService, FileId, SymbolTable as _,
    SymbolTableService, SymbolText, Tree,
};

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
fn collect_attr_names(tree: &Tree<'_>, symbols: &mut ryo_language::Symbols) -> Vec<String> {
    let paths = super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::file_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
            ElementReadsService,
        ),
        ElementReadsService,
        ryo_language::CellsService,
    );
    let mut names = Vec::new();
    for pos in ElementReadsService.positions(tree.elements) {
        for path in paths.written_paths(tree, pos) {
            let sym = paths.path_name(tree, symbols, path);
            if let SymbolText::Text(name) = SymbolTableService.text_of(symbols, tree.source, sym) {
                names.push(<&str>::from(name).to_owned());
            }
        }
    }
    names
}

/// Runs one `attribute_paths` test scenario.
fn subject(scenario: Input) -> Value {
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
            let names = collect_attr_names(&tree, &mut symbols);
            Box::leak(names.join(",").into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
