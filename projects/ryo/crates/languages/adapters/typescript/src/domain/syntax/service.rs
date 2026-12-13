//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and classifies comments.

use super::constants::{DOC_OPEN, EMPTY_BLOCK};
use super::types::{Kind, PatternNode};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, NameText};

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

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
#[must_use = "returns whether the syntax flag is raised"]
pub(crate) fn syntax_flag(flag: NameText<'_>) -> Flag {
    if <&str>::from(flag) == super::constants::RAISED_FLAG {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
