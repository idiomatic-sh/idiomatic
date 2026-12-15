//! The `labels` service's cases: HTML `id` and `<a name=...>` anchor extraction.
use super::interface::LabelsServicePort;
use super::types::{HtmlSpan, HtmlText};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Position;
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
    super::factory::new(QuietKit).visit_anchors(
        std::iter::once(HtmlSpan {
            id: Position::from(0_u32),
            html: HtmlText(html),
        }),
        &mut found,
        |found, _, anchor| found.push(anchor.0),
    );
    Cow::Owned(found.join(","))
}

#[test]
fn succeeds() {
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Defines,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::labels::service::LabelsService.visit_anchors"
            ),
            "defines/input.md",
            include_bytes!("../../../tests/fixtures/relations/defines/input.md")
        ),
        8
    );
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |html| Ok(subject(html)));
}

/// The selected visitor sees the anchor name and its actual source position.
fn check(service: &impl LabelsServicePort) {
    let id = Position::from(5_u32);
    let input = HtmlSpan {
        id,
        html: HtmlText("<a name='top' id='next'>"),
    };
    let mut found = Vec::new();
    let expected = [(id, "top"), (id, "next")];
    assert_ne!(found, expected);
    service.visit_anchors(std::iter::once(input), &mut found, |rows, at, anchor| {
        rows.push((at, anchor.0));
    });
    assert_eq!(found, expected);
}
