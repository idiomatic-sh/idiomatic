//! Unit tests for the `visibilities` domain service.
use super::interface::VisibilitiesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;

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
fn subject(service: &impl VisibilitiesServicePort, scenario: Input) -> Value {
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
            let (elements, _symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|at| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
                        == Kind::Node(Node::Visibility)
                })
                .and_then(|at| service.visible(&tree, at).next())
                .is_some_and(|decl| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, decl)
                        == Kind::Node(Node::Fn)
                });
            if found { "fn" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::visibilities(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
fn check(service: &impl VisibilitiesServicePort) {
    assert_eq!(subject(service, Scenario::PublicFunction), "fn");
}
