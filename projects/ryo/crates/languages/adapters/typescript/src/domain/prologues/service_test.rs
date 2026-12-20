//! Unit cases for `ProloguesService`.
use super::interface::DirectiveRowsServicePort as _;
use super::interface::ProloguesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::{Branch, Leaf};
use ryo_language::DirectiveRow;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::TreesServicePort as FileTrees;

type Input = ();
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("directive_argument_is_empty_text"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

fn subject(service: &impl ProloguesServicePort, (): ()) -> String {
    let mut dict = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    let sym = service.argument(&mut sink);
    Option::<NameText<'_>>::from(syntax.text_of(&sink, sym))
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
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

/// Preserve the directive spelling while clearing its argument.
fn check<Provider>(service: &Provider)
where
    Provider: ProloguesServicePort,
{
    let mut sample = fixture::sample(
        b"'use strict';",
        &[Branch(
            Node::ExpressionStatement,
            0,
            13,
            &[Branch(Node::Literal, 0, 12, &[Leaf(Token::String, 0, 12)])],
        )],
    );

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["use strict", ""]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(service.argument(&mut sink), 1_u32.into());
    assert_eq!(
        service.directive(&input, &mut sink, 1_u32.into()),
        super::types::PrologueDirective::Present(0_u32.into())
    );
    let mut directive_out = fixture::rows([]);
    let directive_expected = fixture::rows([DirectiveRow {
        file: 0_u32.into(),
        kind: 0_u32.into(),
        text: 1_u32.into(),
        span: fixture::span(0, 13),
    }]);
    assert_ne!(directive_out, directive_expected);
    Provider::DirectiveRows::from((service, &mut directive_out)).directive_rows(&input, &mut words);
    assert_eq!(directive_out, directive_expected);
}
