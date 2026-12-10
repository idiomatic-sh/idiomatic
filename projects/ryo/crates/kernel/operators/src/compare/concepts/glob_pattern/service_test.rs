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
