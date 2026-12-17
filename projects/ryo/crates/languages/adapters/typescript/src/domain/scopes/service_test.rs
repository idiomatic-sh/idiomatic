//! Lexical scopes exclude ordinary value expressions.
use super::interface::FunctionRowsServicePort as _;
use super::interface::ScopeRowsServicePort as _;
use super::interface::ScopesServicePort;
use super::types::LexicalScope;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::{Branch, Leaf};
use ryo_language::FunctionRow;
use ryo_language::ScopeRow;

type Input = Kind;
type Value = LexicalScope;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_file_is_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Program),
        expect: Expect::Value(LexicalScope::Opens),
    },
    Case {
        name: CaseName("a_block_owns_lexical_bindings"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::BlockStatement),
        expect: Expect::Value(LexicalScope::Opens),
    },
    Case {
        name: CaseName("a_call_is_not_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::CallExpression),
        expect: Expect::Value(LexicalScope::Continues),
    },
];

/// Whether the row's kind opens a scope.
fn subject(service: &impl ScopesServicePort, input: Input) -> Value {
    service.opens(input)
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// A named function opens a scope and belongs to the outer program.
fn check<Provider>(service: &Provider)
where
    Provider: ScopesServicePort,
{
    let mut sample = fixture::sample(
        b"function f(){}",
        &[Branch(
            Node::FunctionDeclaration,
            0,
            14,
            &[
                Branch(Node::Identifier, 9, 10, &[]),
                Leaf(Token::Punctuator, 10, 11),
                Leaf(Token::Punctuator, 11, 12),
            ],
        )],
    );

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["f"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(
        service.opens(Kind::Node(Node::FunctionDeclaration)),
        LexicalScope::Opens
    );
    assert_eq!(service.enclosing(&input, 2_u32.into()), 1_u32.into());
    assert_eq!(service.owner(&input, 2_u32.into()), 1_u64.into());
    assert_eq!(
        service.function_form(&input, 1_u32.into()),
        super::types::Declaredness::Function
    );
    assert_eq!(
        service.function_name(&input, &mut sink, 1_u32.into()),
        0_u32.into()
    );
    let mut scope_out = fixture::rows([]);
    let scope_expected = fixture::rows([
        ScopeRow {
            file: 0_u32.into(),
            parent: 0_u64.into(),
            child: 0_u64.into(),
            span: fixture::span(0, 14),
        },
        ScopeRow {
            parent: 0_u64.into(),
            child: 1_u64.into(),
            file: 0_u32.into(),
            span: fixture::span(0, 14),
        },
    ]);
    assert_ne!(scope_out, scope_expected);
    Provider::ScopeRows::from((service, &mut scope_out)).scope_rows(&input);
    assert_eq!(scope_out, scope_expected);
    let mut function_out = fixture::rows([]);
    let function_expected = fixture::rows([FunctionRow {
        file: 0_u32.into(),
        id: 1_u64.into(),
        name: 0_u32.into(),
        span: fixture::span(0, 14),
    }]);
    assert_ne!(function_out, function_expected);
    Provider::FunctionRows::from((service, &mut function_out)).function_rows(&input, &mut words);
    assert_eq!(function_out, function_expected);
}
