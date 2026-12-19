//! The types of the `patterns` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use super::constants::REGEXP_CONSTRUCTOR;
use crate::domain::file_view::types::{TokenOrdinal, TokenSpellings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;

/// The role of a pattern element under its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternRole {
    /// What the parent holds: its alternatives, terms, contents or quantified term.
    Body,
    /// The low end of a range.
    Min,
    /// The high end of a range.
    Max,
}

/// Whether a file contains a regex carrier requiring lazy pattern parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CarrierPresence {
    /// No regex literal or `RegExp(...)` constructor call was found.
    #[default]
    Absent,
    /// At least one carrier was found.
    Present,
}

/// Detects whether `tree` contains any `RegExp(...)` or `new RegExp(...)` constructor call.
impl From<(&FileColumns, NameText<'_>, &TokenSpellings)> for CarrierPresence {
    fn from((tree, script, decoded): (&FileColumns, NameText<'_>, &TokenSpellings)) -> Self {
        let calls = &tree[syntax_types::kind_bits(Kind::Node(Node::CallExpression))];
        let news = &tree[syntax_types::kind_bits(Kind::Node(Node::NewExpression))];
        let node_count = usize::from(FileSummary::from(tree).nodes);
        for &call in calls.iter().chain(news.iter()) {
            let Some(callee) =
                Element::from((tree, call))
                    .children
                    .iter()
                    .copied()
                    .find(|&child| {
                        matches!(
                            syntax_types::kind_of(Element::from((tree, child)).kind),
                            Kind::Node(_)
                        )
                    })
            else {
                continue;
            };
            if syntax_types::kind_of(Element::from((tree, callee)).kind)
                != Kind::Node(Node::Identifier)
            {
                continue;
            }
            let name = Element::from((tree, callee))
                .children
                .iter()
                .copied()
                .find(|&child| {
                    matches!(
                        syntax_types::kind_of(Element::from((tree, child)).kind),
                        Kind::Token(Token::Identifier | Token::Keyword)
                    )
                })
                .and_then(|token_pos| {
                    let Ok(index) = usize::try_from(u32::from(token_pos)) else {
                        return None;
                    };
                    let ordinal = index.checked_sub(node_count)?;
                    let Ok(ordinal_u32) = u32::try_from(ordinal) else {
                        return None;
                    };
                    let Ok(found) = decoded
                        .places
                        .binary_search_by_key(&TokenOrdinal(ordinal_u32), |entry| entry.token)
                    else {
                        return None;
                    };
                    let entry = *decoded.places.get(found)?;
                    let Ok(from) = usize::try_from(u32::from(entry.start)) else {
                        return None;
                    };
                    let Ok(to) = usize::try_from(u32::from(entry.end)) else {
                        return None;
                    };
                    decoded.texts.0.get(from..to).map(NameText::from)
                })
                .or_else(|| {
                    let source = <&str>::from(script);
                    let span = Element::from((tree, callee)).span;
                    let Ok(from) = usize::try_from(u32::from(span.start)) else {
                        return None;
                    };
                    let Ok(to) = usize::try_from(u32::from(span.end)) else {
                        return None;
                    };
                    source.get(from..to).map(NameText::from)
                });
            if name.is_some_and(|word| <&str>::from(word) == REGEXP_CONSTRUCTOR) {
                return Self::Present;
            }
        }
        Self::Absent
    }
}

/// Detects whether `tree` carries any regex literal (`/.../`) or `RegExp(...)` constructor call.
impl From<(&FileColumns, ByteSlice<'_>, NameText<'_>, &TokenSpellings)> for CarrierPresence {
    fn from(
        (tree, raw, script, decoded): (&FileColumns, ByteSlice<'_>, NameText<'_>, &TokenSpellings),
    ) -> Self {
        let bytes = <&[u8]>::from(raw);
        for &lit in &tree[syntax_types::kind_bits(Kind::Node(Node::Literal))] {
            let start = usize::try_from(u32::from(Element::from((tree, lit)).span.start))
                .unwrap_or(usize::MAX);
            if bytes.get(start) == Some(&b'/') {
                return Self::Present;
            }
        }
        Self::from((tree, script, decoded))
    }
}
