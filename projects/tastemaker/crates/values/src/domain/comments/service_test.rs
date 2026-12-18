//! Check which comment bodies the shared comment relation sends to directive processing.
use super::service::{comment, deletion, ignoring};
use super::types::{ByteSpan, CommentKind, CommentText, Documentation, Passing};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::findings::types::ByteOffset;
use crate::domain::paths::types::RepoPath;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The language has already stripped its comment delimiters.
type Input = (&'static str, Documentation);
type Failure = ();

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    passing: Passing,
    read_for_ignores: bool,
    deletion: Option<Cow<'static, str>>,
}

type Value = Outcome;

const ORDINARY: Value = Outcome {
    passing: Passing::Kept,
    read_for_ignores: false,
    deletion: None,
};

const DIRECTIVE: Value = Value {
    passing: Passing::Passed,
    read_for_ignores: true,
    deletion: None,
};

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_comment_of_one_line_may_hold_an_ignore"),
        word: Word::Succeeds,
        input: || (" tastemaker-ignore[p/rule]: why", Documentation::Plain),
        expect: Expect::Value(DIRECTIVE),
    },
    Case {
        name: CaseName("a_comment_of_several_lines_holds_none"),
        word: Word::Succeeds,
        input: || {
            (
                " first\n tastemaker-ignore[p/rule]: why\n",
                Documentation::Plain,
            )
        },
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_legacy_ignore_prefix_is_an_ordinary_comment"),
        word: Word::Succeeds,
        input: || (" ignore: p/rule - why", Documentation::Plain),
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_bracketed_directive_is_selected_even_in_documentation"),
        word: Word::Succeeds,
        input: || ("\ttastemaker-ignore[p/rule]: why", Documentation::Documents),
        expect: Expect::Value(DIRECTIVE),
    },
    Case {
        name: CaseName("a_malformed_directive_still_selects_its_file_for_diagnosis"),
        word: Word::Succeeds,
        input: || (" tastemaker-ignore: missing brackets", Documentation::Plain),
        expect: Expect::Value(DIRECTIVE),
    },
    Case {
        name: CaseName("a_longer_word_is_not_a_directive"),
        word: Word::Succeeds,
        input: || ("tastemaker-ignored[p/rule]: why", Documentation::Plain),
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_marker_quoted_inside_a_comment_is_not_a_directive"),
        word: Word::Succeeds,
        input: || {
            (
                " nested /* tastemaker-ignore[p/rule]: why */",
                Documentation::Plain,
            )
        },
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_bracketed_directive_cannot_span_comment_lines"),
        word: Word::Succeeds,
        input: || {
            (
                "tastemaker-ignore[p/rule]: first\nsecond",
                Documentation::Plain,
            )
        },
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_deletion_retains_interior_punctuation_and_never_selects_an_ignore"),
        word: Word::Succeeds,
        input: || {
            (
                "  tastemaker-delete:  ticket: 34 - moved  ",
                Documentation::Plain,
            )
        },
        expect: Expect::Value(Value {
            deletion: Some(Cow::Borrowed("ticket: 34 - moved")),
            ..ORDINARY
        }),
    },
    Case {
        name: CaseName("an_empty_deletion_payload_is_distinct_from_no_marker"),
        word: Word::Succeeds,
        input: || ("tastemaker-delete:\t ", Documentation::Plain),
        expect: Expect::Value(Value {
            deletion: Some(Cow::Borrowed("")),
            ..ORDINARY
        }),
    },
    Case {
        name: CaseName("a_missing_colon_does_not_hide_an_instruction"),
        word: Word::Succeeds,
        input: || ("tastemaker-delete text", Documentation::Plain),
        expect: Expect::Value(Value {
            deletion: Some(Cow::Borrowed("text")),
            ..ORDINARY
        }),
    },
    Case {
        name: CaseName("a_bare_marker_is_unfinished"),
        word: Word::Succeeds,
        input: || ("tastemaker-delete", Documentation::Plain),
        expect: Expect::Value(Value {
            deletion: Some(Cow::Borrowed("")),
            ..ORDINARY
        }),
    },
    Case {
        name: CaseName("a_longer_name_is_not_an_instruction"),
        word: Word::Succeeds,
        input: || ("tastemaker-deleted: text", Documentation::Plain),
        expect: Expect::Value(ORDINARY),
    },
    Case {
        name: CaseName("a_deletion_example_in_prose_is_ordinary_text"),
        word: Word::Succeeds,
        input: || ("example tastemaker-delete: content", Documentation::Plain),
        expect: Expect::Value(ORDINARY),
    },
];

fn subject((text, documentation): Input) -> Value {
    let span = ByteSpan {
        start: ByteOffset(0),
        end: ByteOffset(text.len()),
    };
    let parsed = comment(span, documentation, CommentText(text));
    match &parsed.kind {
        CommentKind::Line(body) => {
            assert!(!text.contains('\n'));
            assert_eq!(body.0.as_ref(), text);
        }
        CommentKind::Other => {
            assert!(text.contains('\n'));
        }
    }
    let passing = parsed.passing;
    let files = BTreeMap::from([(RepoPath("example".into()), vec![parsed])]);
    Value {
        passing,
        read_for_ignores: ignoring(&files).next().is_some(),
        deletion: deletion(CommentText(text)).map(|instruction| Cow::Borrowed(instruction.0)),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
