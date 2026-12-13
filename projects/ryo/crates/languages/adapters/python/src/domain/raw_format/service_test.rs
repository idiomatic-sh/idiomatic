//! The `raw_format` service's cases: the body of a raw token.

use super::interface::RawFormat as _;
use super::types::RawFormatToken;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// A raw string token.
type Input = &'static str;
/// The body, as text.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bytes_token_has_no_format_body"),
        word: Word::Succeeds,
        input: || "rb'%d'",
        expect: Expect::Value("None"),
    },
    Case {
        name: CaseName("a_triple_quoted_token_has_its_inner_body"),
        word: Word::Succeeds,
        input: || "'''%s'''",
        expect: Expect::Value("Some(\"%s\")"),
    },
];

fn subject(token: Input) -> &'static str {
    Box::leak(
        format!(
            "{:?}",
            super::service::RawFormatService::new(
                crate::domain::node::service::NodeService,
                crate::domain::model_names::service::ModelNamesService,
                crate::composition::format_syntax(
                    crate::domain::model_names::service::ModelNamesService,
                    crate::fixtures::contract::QuietKit
                ),
                crate::fixtures::contract::QuietKit
            )
            .body(RawFormatToken(token))
            .map(|each| each.0)
        )
        .into_boxed_str(),
    )
}

#[test]
fn succeeds() {
    shared_format();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A raw-format reader lends one vocabulary to successive segment and field projections.
fn shared_format() {
    use crate::domain::format_syntax::interface::FormatSyntax as _;
    use crate::domain::format_syntax::types::{FormatFlags, FormatProperty};
    use crate::domain::model_names::service::ModelNamesService;
    use crate::fixtures::contract::QuietKit;
    let grammar = super::service::RawFormatService::new(
        crate::domain::node::service::NodeService,
        ModelNamesService,
        crate::composition::format_syntax(ModelNamesService, QuietKit),
        QuietKit,
    );
    let format = grammar.format();
    assert!(core::ptr::eq(format, grammar.format()));
    assert_eq!(
        format
            .flag_text(FormatFlags {
                alternate_form: FormatProperty::Present,
                sign: FormatProperty::Present,
                ..FormatFlags::default()
            })
            .0,
        "#+"
    );
}
