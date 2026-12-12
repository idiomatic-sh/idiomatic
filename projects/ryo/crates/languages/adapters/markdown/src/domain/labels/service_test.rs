//! The `labels` service's cases: HTML `id` and `<a name=...>` anchor extraction.

use super::interface::Labels as _;
use super::service::LabelsService;
use super::types::{HtmlSpan, HtmlText};
use crate::cases::{Case, CaseName, Expect, Word, run};
use std::borrow::Cow;

/// Raw HTML input.
type Input = &'static str;
/// Anchors joined by comma.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("extracts_id_from_div_and_name_from_anchor"),
        word: Word::Succeeds,
        input: || "<div id=\"intro\"></div><a name='top'></a>",
        expect: Expect::Value(Cow::Borrowed("intro,top")),
    },
    Case {
        name: CaseName("ignores_closing_tags_comments_and_non_anchor_name"),
        word: Word::Succeeds,
        input: || "<!-- id=\"x\" --><div name=\"ignored\"></div></div id=\"closed\">",
        expect: Expect::Value(Cow::Borrowed("")),
    },
    Case {
        name: CaseName("extracts_unquoted_id"),
        word: Word::Succeeds,
        input: || "<span id=bare></span>",
        expect: Expect::Value(Cow::Borrowed("bare")),
    },
];

/// Runs anchor extraction over raw HTML.
fn subject(html: Input) -> Value {
    let mut found = Vec::new();
    LabelsService::new(&crate::fixtures::contract::QuietKit).visit_anchors(
        std::iter::once(HtmlSpan {
            id: ryo_language::Position::from(0_u32),
            html: HtmlText(html),
        }),
        |_, anchor| found.push(anchor.0),
    );
    Cow::Owned(found.join(","))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |html| Ok(subject(html)));
}
