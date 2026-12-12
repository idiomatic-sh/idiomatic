//! Verify interpreted glob matching across wildcards, classes, braces, and escapes.
use super::service::{class_close, matches};
use crate::compare::concepts::glob_pattern::types::{
    Alternated, GlobIndex, GlobMatch, GlobPiece, GlobText, Negation, Subject,
};

#[test]
fn interprets_wildcards_classes_braces_and_escapes() {
    assert_eq!(
        matches(GlobText("src/**/lib.rs"), Subject("src/lib.rs")),
        GlobMatch::Matches
    );
    assert_eq!(
        matches(GlobText("src/**/lib.rs"), Subject("src/a/b/lib.rs")),
        GlobMatch::Matches
    );
    assert_eq!(
        matches(GlobText("a[!0-9]c"), Subject("abc")),
        GlobMatch::Matches
    );
    assert_eq!(
        matches(GlobText("a[!0-9]c"), Subject("a5c")),
        GlobMatch::Differs
    );
    assert_eq!(
        matches(GlobText("pre{,é}post"), Subject("prepost")),
        GlobMatch::Matches
    );
    assert_eq!(
        matches(GlobText(r"a\*b"), Subject("a*b")),
        GlobMatch::Matches
    );
    assert_eq!(
        matches(GlobText(r"a\*b"), Subject("axb")),
        GlobMatch::Differs
    );
    let close = class_close(
        Alternated {
            before: GlobPiece("[!a-z]"),
            alternative: GlobPiece::default(),
            after: GlobPiece::default(),
        },
        GlobIndex(0),
    )
    .expect("negated class closes");
    assert_eq!(close.close, GlobIndex(5));
    assert_eq!(close.negation, Negation::Negated);
}

#[test]
fn prepare_pattern_chooses_only_mandatory_literals_and_keeps_original_bytes() {
    use super::interface::GlobInterpretation as _;
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::compare::service::ScalarFunctions::new(kit.clone());
    for (text, expected) in [
        ("a?c", "a"),
        ("[ab]*tail?x", "tail"),
        ("é?x", ""),
        ("a[bc", ""),
        ("**/name", ""),
        ("a{b,c}", ""),
        ("a\\*b", ""),
    ] {
        let pattern = owner.prepare_pattern(GlobText(text));
        assert_eq!(&*pattern.pattern.0, text);
        assert_eq!(
            text.get(pattern.required.start.0..pattern.required.end.0)
                .unwrap(),
            expected
        );
    }
    let recording = kit.snapshot().expect("each pattern closed");
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::compare::concepts::glob_pattern::service::prepare_pattern"];
    assert_eq!(point.calls, 7);
    assert_eq!(point.outcomes["RequiredLiteral"], 2);
    assert_eq!(point.outcomes["Unfiltered"], 5);
}
