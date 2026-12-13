//! Unit tests for the `resolutions` domain service.

use super::interface::Resolutions as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};

/// Scenarios exercising `Resolutions`.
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
fn subject(scenario: Input) -> Value {
    let syntax = crate::rust_syntax(crate::fixtures::contract::QuietKit);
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
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let resolutions = crate::build_walk(crate::fixtures::contract::QuietKit)
                .ports
                .files
                .writers
                .resolutions;
            let resolved = ElementReadsService
                .positions(&elements)
                .find(|at| syntax.kind(&tree, *at) == Kind::Node(Node::PathType))
                .and_then(|at| {
                    let sym = resolutions.plain_type_name(&tree, at)?;
                    let def = resolutions.binding_of(&tree, at, sym)?;
                    Some(syntax.kind(&tree, def) == Kind::Node(Node::Struct))
                })
                .unwrap_or(false);
            if resolved { "resolved" } else { "unresolved" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
