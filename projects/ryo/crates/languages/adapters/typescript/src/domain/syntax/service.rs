//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and classifies comments and numeric literals.

use super::constants::{DOC_OPEN, EMPTY_BLOCK, FLOAT_NUMBER, LEGACY_OCTAL_PREFIX};
use super::types::{Kind, PatternNode};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{Decoded as _, DecodedService, Flag, FloatBits, NameText};

/// Stack buffer capacity matching `ryo_language::WRITTEN_DIGITS_BYTES` for formatting written float digits.
const WRITTEN_DIGITS_CAPACITY: usize = 1026;

ryo_language::kinds!(pub Kind { Node(Node), Token(Token), Extra(Extra), Pattern(PatternNode) } unknown Kind::Extra(Extra::Error));

/// Whether a comment written as `raw` is documentation.
#[must_use = "returns whether the comment is documentation"]
pub(crate) fn documentation_of(raw: NameText<'_>) -> Flag {
    let raw = <&str>::from(raw);
    if raw.starts_with(DOC_OPEN) && raw != EMPTY_BLOCK {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether a numeric literal written as `raw`, of the parser's `kind` and `value`, writes digits its value gives back.
#[must_use = "returns whether the literal digits round-trip exactly"]
pub(crate) fn exactness_of(
    kind: Option<NameText<'_>>,
    value: Option<NameText<'_>>,
    raw: NameText<'_>,
) -> Flag {
    if kind.map(<&str>::from) != Some(FLOAT_NUMBER) {
        return Flag::Raised;
    }
    let Some(raw_value) = value else {
        return Flag::Lowered;
    };
    let Ok(parsed_value) = <&str>::from(raw_value).parse::<f64>() else {
        return Flag::Lowered;
    };
    let raw = <&str>::from(raw).as_bytes();
    let (prefix, rest) = match raw {
        [
            b'0',
            prefix @ (b'x' | b'X' | b'o' | b'O' | b'b' | b'B'),
            rest @ ..,
        ] => (Some([b'0', prefix.to_ascii_lowercase()]), rest),
        [b'0', rest @ ..]
            if !rest.is_empty() && rest.iter().all(|byte| matches!(byte, b'0'..=b'7')) =>
        {
            (Some(LEGACY_OCTAL_PREFIX), rest)
        }
        decimal => (None, decimal),
    };
    let decimal = prefix.is_none();
    let mut digits = [0_u8; WRITTEN_DIGITS_CAPACITY];
    let mut length = 0;
    let significant = rest
        .iter()
        .take_while(|byte| !decimal || !matches!(byte, b'e' | b'E'))
        .filter(|byte| **byte != b'_')
        .skip_while(|byte| **byte == b'0');
    for byte in prefix.iter().flatten().chain(significant) {
        let Some(slot) = digits.get_mut(length) else {
            return Flag::Lowered;
        };
        *slot = *byte;
        length += 1;
    }
    match digits.get(..length).map(std::str::from_utf8) {
        Some(Ok(text)) => DecodedService.exact_digits(
            NameText::from(text),
            FloatBits::from(parsed_value.to_bits()),
        ),
        Some(Err(_)) | None => Flag::Lowered,
    }
}

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
#[must_use = "returns whether the syntax flag is raised"]
pub(crate) fn syntax_flag(flag: NameText<'_>) -> Flag {
    if <&str>::from(flag) == super::constants::RAISED_FLAG {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
