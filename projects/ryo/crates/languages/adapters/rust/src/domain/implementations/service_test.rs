//! Unit tests for the `implementations` domain service.

use super::interface::Implementations as _;
use super::service::ImplementationsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{
    ByteSlice, ElementReads as _, ElementReadsService, FileId, SymbolTable as _,
    SymbolTableService, SymbolText, Tree,
};

/// Scenarios exercising `ImplementationsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Extracts the header name of a trait `impl`.
    TraitImplHeader,
}

/// Case table for `implementations`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reads_impl_header_name"),
    word: Word::Succeeds,
    input: || Scenario::TraitImplHeader,
    expect: Expect::Value("nonempty"),
}];

/// Runs one `implementations` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::TraitImplHeader => {
            let piece = tree_of("impl A for B {}")
                .or_else(|| tree_of("impl S {}"))
                .unwrap_or_else(|| {
                    crate::scripted_tree!(SourceFile {
                        Impl {
                            ImplKw("impl"),
                            Whitespace(" "),
                            PathType { Path { PathSegment { NameRef { Ident("S") } } } },
                            Whitespace(" "),
                            AssocItemList { LCurly("{"), RCurly("}") }
                        }
                    })
                });
            let (elements, mut symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ElementReadsService
                .positions(&elements)
                .find(|at| kind(&tree, *at) == Kind::Node(Node::Impl))
                .and_then(|at| ImplementationsService.implemented(&tree, &mut symbols, at))
                .is_some_and(|header| {
                    matches!(
                        SymbolTableService.text_of(&symbols, tree.source, header.name),
                        SymbolText::Text(name) if !<&str>::from(name).is_empty()
                    )
                });
            if found { "nonempty" } else { "empty" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
