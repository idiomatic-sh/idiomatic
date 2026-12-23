//! The standard distinctions Oxc stores in discriminants rather than distinct node types.
use super::NodeMapping;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind as SyntaxKind;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Statement;
use oxc_parser::{Kind, Parser};
use oxc_span::SourceType;

#[derive(Clone, Copy, Debug)]
enum Given {
    One(&'static str),
    Every,
}
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Kind(NodeMapping),
    Accounted(bool),
}
type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_declaration_keeps_its_identity"),
        word: Word::Succeeds,
        input: || Given::One("function run() {}"),
        expect: Expect::Value(Seen::Kind(NodeMapping::Emit(Node::FunctionDeclaration))),
    },
    Case {
        name: CaseName("ambient_function_is_not_a_function_body"),
        word: Word::Succeeds,
        input: || Given::One("declare function run(): void;"),
        expect: Expect::Value(Seen::Kind(NodeMapping::Emit(Node::TSDeclareFunction))),
    },
    Case {
        name: CaseName("class_declaration_keeps_its_identity"),
        word: Word::Succeeds,
        input: || Given::One("class Counter {}"),
        expect: Expect::Value(Seen::Kind(NodeMapping::Emit(Node::ClassDeclaration))),
    },
    Case {
        name: CaseName("every_kind_of_the_library_is_mapped_or_dropped"),
        word: Word::Succeeds,
        input: || Given::Every,
        expect: Expect::Value(Seen::Accounted(true)),
    },
];

/// Every lexer kind comes from Oxc's own inventory, including kinds not emitted as source tokens.
fn library_kinds() -> Vec<Kind> {
    Kind::VARIANTS.to_vec()
}
/// Parser-control markers have no token in the standard tree; comments are supplied separately.
const DROPPED: &[(Kind, &str)] = &[
    (Kind::Eof, "end of input is not a source token"),
    (
        Kind::Skip,
        "comments and whitespace are written from their source ranges",
    ),
    (
        Kind::Undetermined,
        "unrecognized input is an error, never a mapped token",
    ),
    (
        Kind::HashbangComment,
        "hashbang is retained as an extra, outside AST_TOKEN_TYPES",
    ),
];
fn dropped(kind: Kind) -> Option<&'static str> {
    DROPPED
        .iter()
        .find_map(|&(candidate, reason)| (candidate == kind).then_some(reason))
}
/// A lexer kind is mapped or has a documented reason not to produce a standard token.
fn accounted(kind: Kind) -> bool {
    match super::token_kind(kind) {
        Ok(token) => {
            crate::domain::syntax::types::kind_of(crate::domain::syntax::types::kind_bits(
                SyntaxKind::Token(token),
            )) == SyntaxKind::Token(token)
        }
        Err(unrecognized) => dropped(unrecognized).is_some_and(|reason| !reason.is_empty()),
    }
}
fn subject(given: Input) -> Value {
    let Given::One(source) = given else {
        return Seen::Accounted(library_kinds().into_iter().all(accounted));
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::ts()).parse();
    Seen::Kind(match parsed.program.body.first() {
        Some(Statement::FunctionDeclaration(node)) => super::node_kind(AstKind::Function(node)),
        Some(Statement::ClassDeclaration(node)) => super::node_kind(AstKind::Class(node)),
        _ => NodeMapping::Transparent,
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
