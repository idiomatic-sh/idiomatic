//! Unit tests for the `visibilities` domain service.

use super::interface::VisibilitiesServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};

/// Scenarios exercising `VisibilitiesService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Finds the function declaration owning a `pub` visibility node.
    PublicFunction,
}

/// Case table for `visibilities`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("associates_pub_visibility_with_owning_function"),
    word: Word::Succeeds,
    input: || Scenario::PublicFunction,
    expect: Expect::Value("fn"),
}];

/// Runs one `visibilities` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::PublicFunction => {
            let piece = crate::scripted_tree!(SourceFile {
                Fn {
                    Visibility { PubKw("pub") },
                    Whitespace(" "),
                    FnKw("fn"),
                    Whitespace(" "),
                    Name { Ident("f") },
                    ParamList { LParen("("), RParen(")") },
                    Whitespace(" "),
                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } }
                }
            });
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ElementReadsService
                .positions(&elements)
                .find(|at| kind(&tree, *at) == Kind::Node(Node::Visibility))
                .and_then(|at| {
                    super::factory::new(
                        crate::fixtures::contract::QuietKit,
                        crate::fixtures::contracts::file_view(
                            crate::fixtures::contract::QuietKit,
                            ryo_language::testing::dictionaries::factory::new(
                                crate::fixtures::contract::QuietKit,
                            ),
                            ElementReadsService,
                        ),
                        ElementReadsService,
                        ryo_language::CellsService,
                    )
                    .visible(&tree, at)
                    .next()
                })
                .is_some_and(|decl| kind(&tree, decl) == Kind::Node(Node::Fn));
            if found { "fn" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
