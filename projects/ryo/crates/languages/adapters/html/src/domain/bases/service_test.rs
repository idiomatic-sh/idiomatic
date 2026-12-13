//! The `bases` service's cases: a URL of a document is resolved against the base the document names, else against the file.

use super::interface::Bases as _;
use super::service::BasesService;
use super::types::{UrlBuffer, Whose};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{NameText, SourcePath, WrittenTarget};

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
    let bases = BasesService::new(
        ryo_language::TargetsService,
        ryo_language::TargetsService,
        crate::fixtures::contract::QuietKit,
    );
    let at = bases.based(
        SourcePath::from("docs/a.html"),
        base.map(|href| WrittenTarget(NameText::from(href))),
    );
    let mut scratch = UrlBuffer::default();
    let actual = <&str>::from(bases.resolved(
        &at,
        WrittenTarget(NameText::from(written)),
        whose,
        &mut scratch,
    ));
    assert_eq!(actual, expected, "resolved target mismatch");
    String::new()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn only_the_document_base_uses_the_measured_resolver() {
    use crate::inbound::use_cases::walk::fixtures::CountingKit;
    use ryo_language::author::concepts::targets::service::TargetResolutionService;
    use std::sync::atomic::Ordering;

    let kit = CountingKit {
        selected: Some("ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target".into()),
        ..CountingKit::default()
    };
    let bases = BasesService::new(
        TargetResolutionService::owned(kit.clone()),
        ryo_language::TargetsService,
        kit.clone(),
    );
    let at = bases.based(
        SourcePath::from("docs/a.html"),
        Some(WrittenTarget(NameText::from("manual/index.html"))),
    );
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);

    let mut scratch = UrlBuffer::default();
    let link = bases.resolved(
        &at,
        WrittenTarget(NameText::from("guide.html")),
        Whose::Other,
        &mut scratch,
    );
    assert_eq!(<&str>::from(link), "docs/manual/guide.html");
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
}
