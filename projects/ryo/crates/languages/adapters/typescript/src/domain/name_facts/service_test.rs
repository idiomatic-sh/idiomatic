//! Unit cases for `NameFactsService`.
use super::interface::AnnotatesRowsServicePort as _;
use super::interface::InheritsRowsServicePort as _;
use super::interface::NameFactsServicePort;
use super::interface::ParameterRowsServicePort as _;
use super::types::{
    FoundAssignment, FoundIdentifier, FoundString, FoundToken, NameReference, TokenSpelling,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use crate::fixtures::contracts::SyntaxSample;
use fixture::Element::{Branch, Leaf};
use ryo_language::AnnotatesRow;
use ryo_language::DeclarationKind;
use ryo_language::InheritsRow;
use ryo_language::NameText;
use ryo_language::ParameterKind;
use ryo_language::ParameterRow;
use ryo_language::Position;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;

type Input = &'static str;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("line_comment_strips_double_slash"),
        word: Word::Succeeds,
        input: || "// hello",
        expect: Expect::Value(" hello"),
    },
    Case {
        name: CaseName("block_comment_strips_delimiters"),
        word: Word::Succeeds,
        input: || "/* body */",
        expect: Expect::Value(" body "),
    },
    Case {
        name: CaseName("hashbang_strips_prefix"),
        word: Word::Succeeds,
        input: || "#!/usr/bin/env node",
        expect: Expect::Value("/usr/bin/env node"),
    },
];

fn subject(service: &impl NameFactsServicePort, raw: Input) -> Value {
    <&str>::from(service.comment_content(NameText::from(raw)))
}

#[test]
fn succeeds() {
    let (views, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let assembly = crate::domain::word_assembly::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        assembly.clone(),
        ryo_provider_fixtures::terms(QuietKit),
    ));
    let service = super::factory::new(
        QuietKit,
        views,
        syntax,
        assembly,
        ryo_provider_fixtures::terms(QuietKit),
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Check function parameters, type annotations, and a class base.
fn check<Provider>(service: &Provider)
where
    Provider: NameFactsServicePort,
{
    let mut sample = declarations();
    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["f", "x", "identifier", "T", "B"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    let function = Position::from(1_u32);
    let name = Position::from(2_u32);
    let parameter = Position::from(3_u32);
    let class = Position::from(6_u32);
    let base = Position::from(8_u32);
    assert_eq!(
        service.nodes(&input, function).collect::<Vec<_>>(),
        [name, parameter]
    );
    assert_eq!(service.text(&input, name), TokenSpelling("f"));
    assert_eq!(service.written(&input, &mut sink, name), 0_u32.into());
    assert_eq!(service.unknown(), 0xffff_0500_u32.into());
    assert_eq!(
        service.identifier(&input, &mut sink, parameter),
        1_u32.into()
    );
    assert_eq!(service.string(&input, &mut sink, name), FoundString::Absent);
    assert_eq!(
        service.comment_content("//test".into()),
        NameText::from("test")
    );
    let paren = FoundToken::Present(9_u32.into());
    assert_eq!(service.token(&input, function, TokenSpelling("(")), paren);
    assert_eq!(
        service.name_before(&input, function, paren),
        FoundIdentifier::Present(name)
    );
    assert_eq!(service.target(&input, &mut sink, base), 4_u32.into());
    assert_eq!(
        service.parameters(&input, function).collect::<Vec<_>>(),
        [parameter]
    );
    assert_eq!(
        service.parameter_name(&input, &mut sink, parameter),
        1_u32.into()
    );
    assert_eq!(
        service.bindings(&input, parameter).collect::<Vec<_>>(),
        [parameter]
    );
    assert_eq!(
        service.declared(&input, function).collect::<Vec<_>>(),
        [name]
    );
    assert_eq!(
        service.declaration_kind(&input, function),
        DeclarationKind::Function
    );
    assert_eq!(service.referenced(&input, name), NameReference::Binding);
    assert_eq!(
        service.assignment(&input, function),
        FoundAssignment::Absent
    );
    assert_eq!(service.bases(&input, class).collect::<Vec<_>>(), [base]);
    let mut parameter_out = fixture::rows([]);
    let parameter_expected = fixture::rows([ParameterRow {
        file: 0_u32.into(),
        id: 3_u64.into(),
        kind: ParameterKind::Positional,
        refinement: 2_u32.into(),
        name: 1_u32.into(),
        ordinal: 0_i64.into(),
        owner: 1_u64.into(),
        span: fixture::span(11, 14),
    }]);
    assert_ne!(parameter_out, parameter_expected);
    Provider::ParameterRows::from((service, &mut parameter_out)).parameter_rows(&input, &mut words);
    assert_eq!(parameter_out, parameter_expected);
    let mut annotates_out = fixture::rows([]);
    let annotates_expected = fixture::rows([AnnotatesRow {
        file: 0_u32.into(),
        occurrence: 4_u64.into(),
        owner: 3_u64.into(),
        annotation: 3_u32.into(),
        span: fixture::span(13, 14),
    }]);
    assert_ne!(annotates_out, annotates_expected);
    Provider::AnnotatesRows::from((service, &mut annotates_out)).annotates_rows(&input, &mut words);
    assert_eq!(annotates_out, annotates_expected);
    let mut inherits_out = fixture::rows([]);
    let inherits_expected = fixture::rows([InheritsRow {
        file: 0_u32.into(),
        occurrence: 8_u64.into(),
        declaration: 6_u64.into(),
        target: 4_u32.into(),
        span: fixture::span(34, 35),
    }]);
    assert_ne!(inherits_out, inherits_expected);
    Provider::InheritsRows::from((service, &mut inherits_out)).inherits_rows(&input, &mut words);
    assert_eq!(inherits_out, inherits_expected);
}

/// A typed parameter followed by a derived class.
fn declarations() -> SyntaxSample<impl TreeRead> {
    fixture::sample(
        b"function f(x:T){} class C extends B{}",
        &[
            Branch(
                Node::FunctionDeclaration,
                0,
                17,
                &[
                    Branch(Node::Identifier, 9, 10, &[]),
                    Leaf(Token::Punctuator, 10, 11),
                    Branch(
                        Node::Identifier,
                        11,
                        14,
                        &[
                            Leaf(Token::Identifier, 11, 12),
                            Branch(
                                Node::TSTypeAnnotation,
                                12,
                                14,
                                &[Branch(Node::TSTypeReference, 13, 14, &[])],
                            ),
                        ],
                    ),
                    Leaf(Token::Punctuator, 14, 15),
                ],
            ),
            Branch(
                Node::ClassDeclaration,
                18,
                37,
                &[
                    Branch(Node::Identifier, 24, 25, &[]),
                    Leaf(Token::Keyword, 26, 33),
                    Branch(Node::Identifier, 34, 35, &[]),
                ],
            ),
        ],
    )
}
