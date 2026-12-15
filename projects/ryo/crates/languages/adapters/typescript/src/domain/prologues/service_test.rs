//! Unit cases for `ProloguesService`.

use super::interface::ProloguesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::fixtures::{contract::QuietKit, contracts as fixture};
use ryo_language::FrozenDictionary;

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
    let mut dict = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    let sym = service.argument(&mut sink);
    syntax
        .text_of(&sink, sym)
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
    run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Preserve the directive spelling while clearing its argument.
fn check(service: &impl ProloguesServicePort) {
    use crate::domain::nodes::types::Node;
    use crate::domain::tokens::types::Token;
    use crate::fixtures::contracts::{dictionary, rows, span};
    use fixture::Element::{Branch, Leaf};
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
    let mut words = dictionary(QuietKit, &["use strict", ""]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(service.argument(&mut sink), 1_u32.into());
    assert_eq!(
        service.directive(&input, &mut sink, 1_u32.into()),
        Some(0_u32.into())
    );
    let mut directive_out = rows([]);
    let directive_expected = rows([ryo_language::DirectiveRow {
        file: 0_u32.into(),
        kind: 0_u32.into(),
        text: 1_u32.into(),
        span: span(0, 13),
    }]);
    assert_ne!(directive_out, directive_expected);
    service.directive_rows(&input, &mut words, &mut directive_out);
    assert_eq!(directive_out, directive_expected);
}
