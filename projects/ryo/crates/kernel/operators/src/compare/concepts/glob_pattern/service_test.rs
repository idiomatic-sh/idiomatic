//! Verify interpreted glob matching across wildcards, classes, braces, and escapes.
use super::interface::GlobPatternServicePort;
use super::types::{AuthoredGlob, OwnedGlobText};
use crate::compare::concepts::glob_pattern::types::{
    Alternated, ClassClose, ClassOpen, GlobIndex, GlobMatch, GlobPiece, GlobText, Negation, Subject,
};
use GlobMatch::{Differs, Matches};
use instrumentation::recording::Recorder;

#[test]
fn interprets_wildcards_classes_braces_and_escapes() {
    assert_eq!(
        GlobMatch::from((GlobText("src/**/lib.rs"), Subject("src/lib.rs"))),
        Matches
    );
    assert_eq!(
        GlobMatch::from((GlobText("src/**/lib.rs"), Subject("src/a/b/lib.rs"))),
        Matches
    );
    assert_eq!(
        GlobMatch::from((GlobText("a[!0-9]c"), Subject("abc"))),
        Matches
    );
    assert_eq!(
        GlobMatch::from((GlobText("a[!0-9]c"), Subject("a5c"))),
        Differs
    );
    assert_eq!(
        GlobMatch::from((GlobText("pre{,é}post"), Subject("prepost"))),
        Matches
    );
    assert_eq!(
        GlobMatch::from((GlobText(r"a\*b"), Subject("a*b"))),
        Matches
    );
    assert_eq!(
        GlobMatch::from((GlobText(r"a\*b"), Subject("axb"))),
        Differs
    );
    let close = Option::<ClassClose>::from(ClassOpen(
        Alternated {
            before: GlobPiece("[!a-z]"),
            alternative: GlobPiece::default(),
            after: GlobPiece::default(),
        },
        GlobIndex(0),
    ))
    .expect("negated class closes");
    assert_eq!(close.close, GlobIndex(5));
    assert_eq!(close.negation, Negation::Negated);
}

#[test]
fn prepare_pattern_chooses_only_mandatory_literals_and_keeps_original_bytes() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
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

#[test]
fn classes_match_unicode_scalars_in_literals_and_ranges() {
    for (pattern, subject, expected) in [
        ("[é]", "é", Matches),
        ("[é]", "Ã", Differs),
        ("[é]", "©", Differs),
        ("[!é]", "é", Differs),
        ("[^é]", "©", Matches),
        ("[aé中]", "中", Matches),
        ("[è-ê]", "é", Matches),
        ("[è-ê]", "ë", Differs),
        ("[a-λ]", "é", Matches),
        ("[😀-😂]", "😁", Matches),
        ("[!😀-😂]", "😁", Differs),
        ("[😀-😂]", "😃", Differs),
        ("{x,[é]}[中]", "é中", Matches),
        ("[é]{x,[中]}", "é中", Matches),
        ("[é-]", "-", Matches),
        ("[]é]", "]", Matches),
        ("[\0]", "\0", Matches),
        ("[!é]", "", Differs),
    ] {
        assert_eq!(
            GlobMatch::from((GlobText(pattern), Subject(subject))),
            expected,
            "{pattern:?} against {subject:?}"
        );
    }
}

#[test]
fn star_retries_only_at_character_boundaries_and_respects_escapes() {
    for (pattern, subject, expected) in [
        ("*a[é]", "a中aaé", Matches),
        ("*a[!é]", "aé", Differs),
        ("*a[!é]", "a", Differs),
        ("*[é]?", "é", Differs),
        ("*[é]?", "éé中", Matches),
        ("**/[é]", "中/é", Matches),
        ("**/[é]", "中é", Differs),
        (r"\é[中]", "é中", Matches),
        (r"\[é]", "[é]", Matches),
        (r"*\?[é]", "中?é", Matches),
        (r"*\?[é]", "中xé", Differs),
    ] {
        assert_eq!(
            GlobMatch::from((GlobText(pattern), Subject(subject))),
            expected,
            "{pattern:?} against {subject:?}"
        );
    }
}

#[test]
fn prepared_glob_contract() {
    check(&super::factory::new(Recorder::default()));
}

fn check(service: &impl GlobPatternServicePort) {
    let expected = OwnedGlobText {
        pattern: AuthoredGlob("[ab]*tail?".into()),
        required: GlobIndex(5)..GlobIndex(9),
    };
    assert_eq!(service.prepare_pattern(GlobText("[ab]*tail?")), expected);
    let unfiltered = OwnedGlobText {
        pattern: AuthoredGlob("**/name".into()),
        required: GlobIndex(0)..GlobIndex(0),
    };
    assert_eq!(service.prepare_pattern(GlobText("**/name")), unfiltered);
}
