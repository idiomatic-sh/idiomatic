//! Encode attribute paths, literal values and nested members.
use crate::domain::fact_extraction::constants::RAW_PREFIX;
use ra_ap_syntax::ast::{Attr, Expr, Meta, String as StringToken, TokenTree};
use ra_ap_syntax::{
    AstNode as _, AstToken as _, NodeOrToken, SyntaxElement, SyntaxKind, TextRange, WalkEvent,
};
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey};
/// Attribute member is malformed.
#[derive(Clone, Copy, Debug)]
pub(super) enum InvalidDecoration {
    /// Missing or malformed attribute syntax.
    Syntax,
    /// An empty path does not identify an attribute.
    EmptyPath,
}
/// Attribute member payload.
enum Payload<'a> {
    /// A nested list.
    Group(TokenTree),
    /// Standalone name.
    Path,
    /// Literal after an equals sign.
    Literal(&'a SyntaxElement),
}
/// Normalized path key for an attribute member.
type DecorationKey = String;
/// UTF-8 spelling of a captured path.
type PathText = str;
/// Canonical path spelling without trivia or identifier escaping.
fn path_key(parts: &[SyntaxElement]) -> Result<DecorationKey, InvalidDecoration> {
    let mut key = String::new();
    let mut rest = parts;
    while let Some((part, tail)) = rest.split_first() {
        if !key.is_empty() || part.kind() == SyntaxKind::COLON {
            let [first, second, more @ ..] = rest else {
                return Err(InvalidDecoration::Syntax);
            };
            if first.kind() != SyntaxKind::COLON
                || second.kind() != SyntaxKind::COLON
                || first.text_range().end() != second.text_range().start()
                || more.is_empty()
            {
                return Err(InvalidDecoration::Syntax);
            }
            key.push(':');
            key.push(':');
            rest = more;
        } else {
            rest = tail;
            let word = part.as_token().ok_or(InvalidDecoration::Syntax)?.text();
            key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
            continue;
        }
        let (name, suffix) = rest.split_first().ok_or(InvalidDecoration::Syntax)?;
        let word = name.as_token().ok_or(InvalidDecoration::Syntax)?.text();
        key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
        rest = suffix;
    }
    (!key.is_empty())
        .then_some(key)
        .ok_or(InvalidDecoration::EmptyPath)
}

/// Build the canonical key of a leaf, preserving decoded string contents.
fn leaf(
    mut key: DecorationKey,
    value: &Payload<'_>,
    range: TextRange,
) -> Result<SyntaxItem, InvalidDecoration> {
    if let Payload::Literal(value) = value {
        if !value.kind().is_literal()
            && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
        {
            return Err(InvalidDecoration::Syntax);
        }
        if let Some(string) =
            StringToken::cast(value.as_token().ok_or(InvalidDecoration::Syntax)?.clone())
        {
            key.push('=');
            let Ok(decoded) = string.value() else {
                return Err(InvalidDecoration::Syntax);
            };
            key.push_str(&decoded);
        }
    }
    Ok(SyntaxItem {
        key: SyntaxItemKey::Text(key.into_boxed_str()),
        span: ByteSpan {
            start: u32::from(range.start()).into(),
            end: u32::from(range.end()).into(),
        },
    })
}

/// Visit a comma-separated metadata list. Reject invalid lists atomically.
fn members(
    tree: &TokenTree,
    parent: &PathText,
    result: &mut Vec<SyntaxItem>,
) -> Result<(), InvalidDecoration> {
    let children: Vec<_> = tree
        .syntax()
        .children_with_tokens()
        .filter(|part| !part.kind().is_trivia())
        .collect();
    let [open, inner @ .., close] = children.as_slice() else {
        return Err(InvalidDecoration::Syntax);
    };
    if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
        return Err(InvalidDecoration::Syntax);
    }
    for parts in inner.split(|part| part.kind() == SyntaxKind::COMMA) {
        if parts.is_empty() {
            continue;
        }
        let first = parts.first().ok_or(InvalidDecoration::Syntax)?;
        let last = parts.last().ok_or(InvalidDecoration::Syntax)?;
        if parts.len() == 1
            && (first.kind().is_literal()
                || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
        {
            continue;
        }
        let (path, value) = match parts {
            [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => {
                (prefix, Payload::Literal(value))
            }
            [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => (
                prefix,
                Payload::Group(
                    TokenTree::cast(item.as_node().ok_or(InvalidDecoration::Syntax)?.clone())
                        .ok_or(InvalidDecoration::Syntax)?,
                ),
            ),
            path => (path, Payload::Path),
        };
        let mut key = parent.to_owned();
        key.push('/');
        key.push_str(&path_key(path)?);
        if let Payload::Group(list) = value {
            members(&list, &key, result)?;
        } else {
            result.push(leaf(
                key,
                &value,
                first.text_range().cover(last.text_range()),
            )?);
        }
    }
    Ok(())
}

/// Enumerate a parsed decoration's path or recursively scoped members.
pub(super) fn decoration_items(attr: &Attr) -> Result<Vec<SyntaxItem>, InvalidDecoration> {
    let mut meta = attr.meta().ok_or(InvalidDecoration::Syntax)?;
    if let Meta::UnsafeMeta(wrapper) = meta {
        meta = wrapper.meta().ok_or(InvalidDecoration::Syntax)?;
    }
    let mut key = String::new();
    for token in meta
        .path()
        .ok_or(InvalidDecoration::Syntax)?
        .syntax()
        .preorder_with_tokens()
        .filter_map(|event| match event {
            WalkEvent::Enter(item) => Some(item),
            WalkEvent::Leave(_) => None,
        })
        .filter_map(NodeOrToken::into_token)
    {
        if !token.kind().is_trivia() {
            key.push_str(
                token
                    .text()
                    .strip_prefix(RAW_PREFIX)
                    .unwrap_or(token.text()),
            );
        }
    }
    let mut items = Vec::new();
    match meta {
        Meta::TokenTreeMeta(list) => members(
            &list.token_tree().ok_or(InvalidDecoration::Syntax)?,
            &key,
            &mut items,
        )?,
        Meta::PathMeta(_) => items.push(leaf(key, &Payload::Path, attr.syntax().text_range())?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr().ok_or(InvalidDecoration::Syntax)? else {
                return Err(InvalidDecoration::Syntax);
            };
            items.push(leaf(
                key,
                &Payload::Literal(&literal.token().into()),
                attr.syntax().text_range(),
            )?);
        }
        Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => {
            return Err(InvalidDecoration::Syntax);
        }
    }
    Ok(items)
}
