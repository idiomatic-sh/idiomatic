//! The `bases` service's cases: a URL of a document is resolved against the base the document names, else against the file.
use super::interface::BasesServicePort;
use super::types::{Base, BaseHref, LinkTarget, Whose};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::author::concepts::targets::types::ResolvedTarget;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;

/// The `href` of the document's `<base>`, if it has one; the URL written in the document, and whose it is.
type Input = (Option<&'static str>, &'static str, Whose);
/// What the URL names.
type Value = String;
/// Unused failure type for infallible cases.
type Failure = ();

/// Expected target pairs for each case row in `docs/a.html`.
const CASES: &[Case<(Input, &'static str), Value, Failure>] = &[
    Case {
        name: CaseName("a_fragment_only_base_keeps_the_document_directory"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("#section"), "guide.html", Whose::Other),
                "docs/guide.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("with_no_base_a_url_is_resolved_against_the_file"),
        word: Word::Succeeds,
        input: || ((None, "x.html", Whose::Other), "docs/x.html"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_url_is_resolved_against_the_directory_a_base_names"),
        word: Word::Succeeds,
        input: || ((Some("/assets/"), "x.html", Whose::Other), "assets/x.html"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_that_is_a_file_is_the_directory_it_is_in"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("/assets/index.html"), "x.html", Whose::Other),
                "assets/x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_with_a_query_is_its_directory"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("/assets/?v=1"), "x.html", Whose::Other),
                "assets/x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_with_a_fragment_is_its_directory"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("/assets/#top"), "x.html", Whose::Other),
                "assets/x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_file_with_a_query_is_the_directory_it_is_in"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("/assets/index.html?v=1"), "x.html", Whose::Other),
                "assets/x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_query_inside_a_fragment_is_not_a_directory"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("/assets/#more?path=/other/"), "x.html", Whose::Other),
                "assets/x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_base_is_the_file_itself"),
        word: Word::Succeeds,
        input: || ((Some(""), "x.html", Whose::Other), "docs/x.html"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_of_the_root_is_the_root"),
        word: Word::Succeeds,
        input: || ((Some("/"), "x.html", Whose::Other), "x.html"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_base_beside_the_file_is_resolved_against_the_file_first"),
        word: Word::Succeeds,
        input: || ((Some("sub/"), "x.html", Whose::Other), "docs/sub/x.html"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_fragment_alone_is_the_file_whatever_the_base"),
        word: Word::Succeeds,
        input: || ((Some("/assets/"), "#top", Whose::Other), "docs/a.html#top"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_base_elements_own_href_is_resolved_against_the_file"),
        word: Word::Succeeds,
        input: || ((Some("/assets/"), "/assets/", Whose::Base), "assets"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_url_under_a_base_outside_the_run_leaves_the_run_as_written"),
        word: Word::Succeeds,
        input: || {
            (
                (Some("https://cdn.example/"), "x.html", Whose::Other),
                "x.html",
            )
        },
        expect: Expect::Value(String::new()),
    },
];

/// Resolves one `(base, written, whose)` triple and checks it against `expected`.
fn subject(((base, written, whose), expected): (Input, &'static str)) -> Value {
    let service = crate::domain::bases::factory::new(
        QuietKit,
        ryo_language::author::concepts::targets::factory::new(QuietKit),
        ryo_language::author::concepts::targets::factory::new(QuietKit),
    );
    let at = service.based(
        SourcePath::from("docs/a.html"),
        base.map_or(BaseHref::Absent, |href| {
            BaseHref::Declared(WrittenTarget(NameText::from(href)))
        }),
    );
    let target = service.resolved(&at, WrittenTarget(NameText::from(written)), whose);
    let actual = <&str>::from(NameText::from(&target));
    assert_eq!(actual, expected, "resolved target mismatch");
    String::new()
}

/// A link uses the effective document base, never the original document directory.
fn check(service: &impl BasesServicePort) {
    assert_eq!(
        service
            .based(SourcePath::from("pages/about.html"), BaseHref::Absent)
            .base,
        Base::Absent
    );
    let at = service.based(
        SourcePath::from("pages/about.html"),
        BaseHref::Declared(WrittenTarget(NameText::from("/theme/"))),
    );
    assert_eq!(
        service.resolved(
            &at,
            WrittenTarget(NameText::from("index.css")),
            Whose::Other,
        ),
        LinkTarget::Resolved(ResolvedTarget::from(String::from("theme/index.css")))
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_language::author::concepts::targets::factory::new(QuietKit),
        ryo_language::author::concepts::targets::factory::new(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
