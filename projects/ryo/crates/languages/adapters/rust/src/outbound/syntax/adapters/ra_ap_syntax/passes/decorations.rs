//! Read paths and nested arguments from one attribute.
use super::DecorationReader;
use crate::domain::fact_extraction::constants::RAW_PREFIX;
use ra_ap_syntax::SyntaxKind;
use ra_ap_syntax::ast::{Attr, Expr, Meta, String as StringToken, TokenTree};
use ra_ap_syntax::{AstNode as _, Edition, SourceFile};
use ra_ap_syntax::{AstToken as _, NodeOrToken, SyntaxElement, TextRange};
use ryo_language::ByteSpan;

use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};

/// Part of a parsed attribute requested by the engine.
#[derive(Clone, Copy)]
pub(in super::super) enum Decoration {
    /// Fully qualified name.
    Target,
    /// Raw call arguments.
    Arguments,
    /// Nested items.
    Item,
}
/// Resolve metadata while the native tree is borrowed.
pub(in super::super) trait DecorationServicePort {
    /// Report absent metadata on invalid or incomplete expressions.
    fn read(&self, property: Decoration) -> SyntaxValue;
}
impl DecorationServicePort for DecorationReader<'_> {
    fn read(&self, property: Decoration) -> SyntaxValue {
        let root = SourceFile::parse(self.0, Edition::CURRENT).tree();
        let Some(attr) = root.syntax().descendants().find_map(Attr::cast) else {
            return SyntaxValue::Absent;
        };
        match property {
            Decoration::Item => decoration_items(&attr).map_or(SyntaxValue::Absent, |items| {
                SyntaxValue::Items(items.into_boxed_slice())
            }),
            Decoration::Target => attr.path().map_or(SyntaxValue::Absent, |path| {
                SyntaxValue::Text(path.to_string())
            }),
            Decoration::Arguments => attr
                .as_simple_call()
                .map_or(SyntaxValue::Absent, |(_, args)| {
                    SyntaxValue::Text(args.to_string())
                }),
        }
    }
}

/// Attribute member is malformed.
#[derive(Clone, Copy, Debug)]
enum InvalidDecoration {
    /// Missing or malformed attribute syntax.
    Syntax,
    /// An empty path does not identify an attribute.
    EmptyPath,
}
/// Attribute member payload.
#[derive(Clone, Copy)]
enum Payload<'a> {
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
    value: Payload<'_>,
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
        let (path, value, group) = match parts {
            [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => {
                (prefix, Payload::Literal(value), None)
            }
            [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => (
                prefix,
                Payload::Path,
                Some(
                    TokenTree::cast(item.as_node().ok_or(InvalidDecoration::Syntax)?.clone())
                        .ok_or(InvalidDecoration::Syntax)?,
                ),
            ),
            path => (path, Payload::Path, None),
        };
        let mut key = parent.to_owned();
        key.push('/');
        key.push_str(&path_key(path)?);
        if let Some(list) = group {
            members(&list, &key, result)?;
        } else {
            result.push(leaf(
                key,
                value,
                first.text_range().cover(last.text_range()),
            )?);
        }
    }
    Ok(())
}

/// Enumerate a parsed decoration's path or recursively scoped members.
fn decoration_items(attr: &Attr) -> Result<Vec<SyntaxItem>, InvalidDecoration> {
    let mut meta = attr.meta().ok_or(InvalidDecoration::Syntax)?;
    if let Meta::UnsafeMeta(wrapper) = meta {
        meta = wrapper.meta().ok_or(InvalidDecoration::Syntax)?;
    }
    let mut key = String::new();
    for token in meta
        .path()
        .ok_or(InvalidDecoration::Syntax)?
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
        Meta::TokenTreeMeta(list) => members(
            &list.token_tree().ok_or(InvalidDecoration::Syntax)?,
            &key,
            &mut items,
        )?,
        Meta::PathMeta(_) => items.push(leaf(key, Payload::Path, attr.syntax().text_range())?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr().ok_or(InvalidDecoration::Syntax)? else {
                return Err(InvalidDecoration::Syntax);
            };
            items.push(leaf(
                key,
                Payload::Literal(&literal.token().into()),
                attr.syntax().text_range(),
            )?);
        }
        Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => {
            return Err(InvalidDecoration::Syntax);
        }
    }
    Ok(items)
}
