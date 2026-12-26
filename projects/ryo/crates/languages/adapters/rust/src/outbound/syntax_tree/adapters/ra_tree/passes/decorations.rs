//! Attribute decoration fact extraction (`DecorationTarget`, `DecorationArguments`, `DecorationItem`).

use super::super::constants::{PATH_SEPARATOR, RAW_PREFIX};
use super::super::schemas;
use super::super::types::{AttrKey, FactMiss, GreenView};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::ast::{Attr, Expr, Meta, String as StringToken, TokenTree};
use ra_ap_syntax::{
    AstNode as _, AstToken as _, NodeOrToken, SyntaxElement, SyntaxKind, SyntaxNode, TextRange,
};
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::{ByteSpan, Flag, SyntaxProperty};

/// Attribute payload variant when reading `DecorationItem` entries.
#[derive(Clone, Copy)]
enum AttrPayload<'a> {
    /// Standalone path.
    Path,
    /// Literal value after `=`.
    Literal(&'a SyntaxElement),
}

/// Optional nested token-tree group attached to an attribute member.
enum MemberGroup {
    /// Leaf entry with no nested argument list.
    Leaf,
    /// Nested parenthesized token-tree list.
    Nested(TokenTree),
}

/// Extract `DecorationTarget`, `DecorationArguments`, or `DecorationItem` without reparsing.
pub(in super::super) fn decoration_fact(
    green: GreenView<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if schemas::raw_kind(green.0.kind().0) != SyntaxKind::ATTR
        || schemas::has_syntax_error(green) == Flag::Raised
    {
        return Err(FactMiss::Inapplicable);
    }
    let root = SyntaxNode::new_root(green.0.to_owned());
    let attr = Attr::cast(root).ok_or(FactMiss::Syntax)?;
    if property == SyntaxProperty::DecorationTarget {
        attr.path()
            .map(|path| SyntaxValue::Text(path.to_string().into()))
            .ok_or(FactMiss::Inapplicable)
    } else if property == SyntaxProperty::DecorationArguments {
        attr.as_simple_call()
            .map(|(_, args)| SyntaxValue::Text(args.to_string().into()))
            .ok_or(FactMiss::Inapplicable)
    } else if property == SyntaxProperty::DecorationItem {
        let items = decoration_items(&attr)?;
        Ok(SyntaxValue::Items(items.into_boxed_slice()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Normalize a path slice from an attribute token tree without trivia or `r#`.
fn attr_path_key(parts: &[SyntaxElement]) -> Result<AttrKey, FactMiss> {
    let mut key = String::new();
    let mut rest = parts;
    while let Some((part, tail)) = rest.split_first() {
        if !key.is_empty() || part.kind() == SyntaxKind::COLON {
            let [first, second, more @ ..] = rest else {
                return Err(FactMiss::Syntax);
            };
            if first.kind() != SyntaxKind::COLON
                || second.kind() != SyntaxKind::COLON
                || first.text_range().end() != second.text_range().start()
                || more.is_empty()
            {
                return Err(FactMiss::Syntax);
            }
            key.push_str(PATH_SEPARATOR);
            rest = more;
        } else {
            rest = tail;
            let word = part.as_token().ok_or(FactMiss::Syntax)?.text();
            key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
            continue;
        }
        let (name, suffix) = rest.split_first().ok_or(FactMiss::Syntax)?;
        let word = name.as_token().ok_or(FactMiss::Syntax)?.text();
        key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
        rest = suffix;
    }
    (!key.is_empty())
        .then_some(AttrKey(key))
        .ok_or(FactMiss::Syntax)
}

/// Build one canonical `DecorationItem` leaf preserving decoded string contents.
fn attr_leaf(
    mut key: AttrKey,
    payload: AttrPayload<'_>,
    range: TextRange,
) -> Result<SyntaxItem, FactMiss> {
    if let AttrPayload::Literal(value) = payload {
        if !value.kind().is_literal()
            && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
        {
            return Err(FactMiss::Syntax);
        }
        if let Some(string) = StringToken::cast(value.as_token().ok_or(FactMiss::Syntax)?.clone()) {
            key.0.push('=');
            let decoded = string.value().map_err(|_error| FactMiss::Syntax)?;
            key.0.push_str(&decoded);
        }
    }
    Ok(SyntaxItem {
        key: SyntaxItemKey::Text(key.0.into_boxed_str()),
        span: ByteSpan {
            start: u32::from(range.start()).into(),
            end: u32::from(range.end()).into(),
        },
    })
}

/// Enumerate comma-separated metadata members inside an attribute token tree.
fn attr_members(
    tree: &TokenTree,
    parent: LexemeText<'_>,
    result: &mut Vec<SyntaxItem>,
) -> Result<(), FactMiss> {
    let children: Vec<_> = tree
        .syntax()
        .children_with_tokens()
        .filter(|part| !part.kind().is_trivia())
        .collect();
    let [open, inner @ .., close] = children.as_slice() else {
        return Err(FactMiss::Syntax);
    };
    if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
        return Err(FactMiss::Syntax);
    }
    for parts in inner.split(|part| part.kind() == SyntaxKind::COMMA) {
        if parts.is_empty() {
            continue;
        }
        let first = parts.first().ok_or(FactMiss::Syntax)?;
        let last = parts.last().ok_or(FactMiss::Syntax)?;
        if parts.len() == 1
            && (first.kind().is_literal()
                || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
        {
            continue;
        }
        let (path, payload, group) = match parts {
            [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => {
                (prefix, AttrPayload::Literal(value), MemberGroup::Leaf)
            }
            [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => (
                prefix,
                AttrPayload::Path,
                MemberGroup::Nested(
                    TokenTree::cast(item.as_node().ok_or(FactMiss::Syntax)?.clone())
                        .ok_or(FactMiss::Syntax)?,
                ),
            ),
            path => (path, AttrPayload::Path, MemberGroup::Leaf),
        };
        let mut key = parent.0.to_owned();
        key.push('/');
        key.push_str(&attr_path_key(path)?.0);
        match group {
            MemberGroup::Nested(nested_tree) => {
                attr_members(&nested_tree, LexemeText(&key), result)?;
            }
            MemberGroup::Leaf => result.push(attr_leaf(
                AttrKey(key),
                payload,
                first.text_range().cover(last.text_range()),
            )?),
        }
    }
    Ok(())
}

/// Enumerate all canonical decoration items from an attribute node.
fn decoration_items(attr: &Attr) -> Result<Vec<SyntaxItem>, FactMiss> {
    let mut meta = attr.meta().ok_or(FactMiss::Syntax)?;
    if let Meta::UnsafeMeta(wrapper) = meta {
        meta = wrapper.meta().ok_or(FactMiss::Syntax)?;
    }
    let mut key = String::new();
    for token in meta
        .path()
        .ok_or(FactMiss::Syntax)?
        .syntax()
        .descendants_with_tokens()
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
        Meta::TokenTreeMeta(list) => attr_members(
            &list.token_tree().ok_or(FactMiss::Syntax)?,
            LexemeText(&key),
            &mut items,
        )?,
        Meta::PathMeta(_) => items.push(attr_leaf(
            AttrKey(key),
            AttrPayload::Path,
            attr.syntax().text_range(),
        )?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr().ok_or(FactMiss::Syntax)? else {
                return Err(FactMiss::Syntax);
            };
            items.push(attr_leaf(
                AttrKey(key),
                AttrPayload::Literal(&literal.token().into()),
                attr.syntax().text_range(),
            )?);
        }
        Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => {
            return Err(FactMiss::Syntax);
        }
    }
    Ok(items)
}
