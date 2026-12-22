//! Check byte recovery and exhaustive Rust grammar kind conversion.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::author::types::ValidatedSource;

use ra_ap_syntax::SyntaxKind;
use ryo_language::author::types::ByteSlice;

#[derive(Clone, Copy, Debug)]
enum Given {
    Every,
    Invalid,
}
type Input = Given;
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Accounted(bool),
    Repaired(bool),
}
type Value = Seen;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_library_kind_has_a_spelling_or_a_reason"),
        word: Word::Succeeds,
        input: || Given::Every,
        expect: Expect::Value(Seen::Accounted(true)),
    },
    Case {
        name: CaseName("repairs_adjacent_and_trailing_invalid_bytes_at_original_offsets"),
        word: Word::Succeeds,
        input: || Given::Invalid,
        expect: Expect::Value(Seen::Repaired(true)),
    },
];
fn subject(given: Input) -> Value {
    match given {
        Given::Every => Seen::Accounted(library_kinds().into_iter().all(accounted)),
        Given::Invalid => {
            let bytes = ByteSlice::from(&b"x\xff\xffok\xe2\x82"[..]);
            let recovered = super::repaired(&ValidatedSource::from(bytes), 7);
            Seen::Repaired(recovered.0 == "x\x01\x01ok\x01\x01")
        }
    }
}
/// Every kind the library names, from the library's own enumeration: its kinds are numbered from zero to `__LAST`, so that a kind the
/// library adds is tested the day it is added and not when a file first meets it.
fn library_kinds() -> Vec<SyntaxKind> {
    (0..=u16::from(SyntaxKind::__LAST))
        .map(SyntaxKind::from)
        .collect()
}

/// Why the language has no kind for a kind of the library, or none when it has one. The match names every kind of the language, so
/// that a kind the language gains is a compile error here until it is said what it is; the library's kinds are named without a
/// wildcard by `kind_of`, so that a kind the library gains fails to compile there until it is mapped or dropped.
fn dropped(kind: SyntaxKind) -> Option<&'static str> {
    match super::kind_of(kind) {
        Kind::Extra(Extra::Other) => Some(
            "the parser's three markers, TOMBSTONE, EOF and __LAST, which no tree it builds holds",
        ),
        Kind::Node(_) | Kind::Token(_) => None,
    }
}

/// Whether the language answers for `kind`: it is dropped with a reason, or it is mapped to the kind of its own name.
fn accounted(kind: SyntaxKind) -> bool {
    if let Some(reason) = dropped(kind) {
        return !reason.is_empty()
            && matches!(
                kind,
                SyntaxKind::TOMBSTONE | SyntaxKind::EOF | SyntaxKind::__LAST
            );
    }
    let ours = super::kind_of(kind);
    syntax_types::kind_of(syntax_types::kind_bits(ours)) == ours
        && <&str>::from(syntax_types::kind_name(ours))
            == format!("{kind:?}").to_lowercase().replace('_', "-")
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
