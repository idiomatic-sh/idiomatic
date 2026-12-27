//! Attribute decoration fact extraction (`DecorationTarget`, `DecorationArguments`, `DecorationItem`).

use super::super::constants::{PATH_SEPARATOR, RAW_PREFIX};
use super::super::schemas;
use super::super::types::{AttrKey, FactMiss, GreenView};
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

/// Active token-tree traversal frame for iterative `DecorationItem` extraction.
struct AttrFrame {
    /// Non-trivia elements inside a parenthesized token tree (including delimiters).
    children: Vec<SyntaxElement>,
    /// Next element index inside `children[1..end]`.
    cursor: usize,
    /// Exclusive index of the closing `R_PAREN` delimiter.
    end: usize,
    /// Length of the shared key buffer representing this frame's parent path prefix.
    prefix_len: usize,
}

/// Next comma-separated member slice inside an `AttrFrame`.
enum MemberSlice<'a> {
    /// No further comma-separated members remain in this frame.
    End,
    /// Borrowed slice of elements forming one candidate attribute member.
    Slice(&'a [SyntaxElement]),
}

/// Action produced by stepping one member inside an `AttrFrame`.
enum MemberAction {
    /// Current token-tree frame is exhausted and should be popped.
    Done,
    /// Current comma-separated entry was empty or a bare literal and skipped.
    Skip,
    /// Emit one leaf `SyntaxItem`.
    Leaf(SyntaxItem),
    /// Descend into a nested parenthesized token-tree frame.
    Push(AttrFrame),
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

/// Append a normalized attribute path slice (without trivia or `r#`) into `key`.
fn attr_path_key_into(parts: &[SyntaxElement], key: &mut String) -> Result<(), FactMiss> {
    let base_len = key.len();
    let mut rest = parts;
    while let Some((part, tail)) = rest.split_first() {
        if key.len() > base_len || part.kind() == SyntaxKind::COLON {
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
    if key.len() > base_len {
        Ok(())
    } else {
        Err(FactMiss::Syntax)
    }
}

/// Append optional literal payload into `key` and construct one canonical `SyntaxItem`.
fn attr_leaf_from_buf(
    key: &mut String,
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
            key.push('=');
            let Ok(decoded) = string.value() else {
                return Err(FactMiss::Syntax);
            };
            key.push_str(&decoded);
        }
    }
    Ok(SyntaxItem {
        key: SyntaxItemKey::Text(Box::from(key.as_str())),
        span: ByteSpan {
            start: u32::from(range.start()).into(),
            end: u32::from(range.end()).into(),
        },
    })
}

/// Build an `AttrFrame` from a borrowed parenthesized `TOKEN_TREE` syntax node.
fn parse_token_tree_frame(node: &SyntaxNode, prefix_len: usize) -> Result<AttrFrame, FactMiss> {
    let children: Vec<_> = node
        .children_with_tokens()
        .filter(|part| !part.kind().is_trivia())
        .collect();
    let [open, .., close] = children.as_slice() else {
        return Err(FactMiss::Syntax);
    };
    if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
        return Err(FactMiss::Syntax);
    }
    let end = children.len() - 1;
    Ok(AttrFrame {
        children,
        cursor: 1,
        end,
        prefix_len,
    })
}

/// Advance `frame.cursor` across the next comma-separated slice inside `frame.children`.
fn next_member_slice(frame: &mut AttrFrame) -> MemberSlice<'_> {
    let start = frame.cursor;
    if start >= frame.end {
        return MemberSlice::End;
    }
    let Some(rest) = frame.children.get(start..frame.end) else {
        frame.cursor = frame.end;
        return MemberSlice::End;
    };
    let offset = rest
        .iter()
        .position(|part| part.kind() == SyntaxKind::COMMA)
        .unwrap_or(rest.len());
    let stop = start + offset;
    frame.cursor = if stop < frame.end {
        stop + 1
    } else {
        frame.end
    };
    match frame.children.get(start..stop) {
        Some(slice) => MemberSlice::Slice(slice),
        None => MemberSlice::End,
    }
}

/// Advance one member of `frame`, reusing `key_buf` without per-iteration string allocation.
fn step_attr_frame(frame: &mut AttrFrame, key_buf: &mut String) -> Result<MemberAction, FactMiss> {
    let prefix_len = frame.prefix_len;
    let MemberSlice::Slice(parts) = next_member_slice(frame) else {
        return Ok(MemberAction::Done);
    };
    if parts.is_empty() {
        return Ok(MemberAction::Skip);
    }
    let first = parts.first().ok_or(FactMiss::Syntax)?;
    let last = parts.last().ok_or(FactMiss::Syntax)?;
    if parts.len() == 1
        && (first.kind().is_literal()
            || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
    {
        return Ok(MemberAction::Skip);
    }
    key_buf.truncate(prefix_len);
    key_buf.push('/');
    match parts {
        [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => {
            attr_path_key_into(prefix, key_buf)?;
            Ok(MemberAction::Leaf(attr_leaf_from_buf(
                key_buf,
                AttrPayload::Literal(value),
                first.text_range().cover(last.text_range()),
            )?))
        }
        [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => {
            attr_path_key_into(prefix, key_buf)?;
            let node = item.as_node().ok_or(FactMiss::Syntax)?;
            let nested = parse_token_tree_frame(node, key_buf.len())?;
            Ok(MemberAction::Push(nested))
        }
        path => {
            attr_path_key_into(path, key_buf)?;
            Ok(MemberAction::Leaf(attr_leaf_from_buf(
                key_buf,
                AttrPayload::Path,
                first.text_range().cover(last.text_range()),
            )?))
        }
    }
}

/// Iteratively enumerate comma-separated metadata members inside an attribute token tree.
fn attr_members(
    tree: &TokenTree,
    key_buf: &mut AttrKey,
    result: &mut Vec<SyntaxItem>,
) -> Result<(), FactMiss> {
    let mut stack = vec![parse_token_tree_frame(tree.syntax(), key_buf.0.len())?];
    while let Some(frame) = stack.last_mut() {
        match step_attr_frame(frame, &mut key_buf.0)? {
            MemberAction::Done => drop(stack.pop()),
            MemberAction::Skip => {}
            MemberAction::Leaf(item) => result.push(item),
            MemberAction::Push(nested) => stack.push(nested),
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
    let mut key = AttrKey(String::new());
    for token in meta
        .path()
        .ok_or(FactMiss::Syntax)?
        .syntax()
        .descendants_with_tokens()
        .filter_map(NodeOrToken::into_token)
    {
        if !token.kind().is_trivia() {
            key.0.push_str(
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
            &mut key,
            &mut items,
        )?,
        Meta::PathMeta(_) => items.push(attr_leaf_from_buf(
            &mut key.0,
            AttrPayload::Path,
            attr.syntax().text_range(),
        )?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr().ok_or(FactMiss::Syntax)? else {
                return Err(FactMiss::Syntax);
            };
            items.push(attr_leaf_from_buf(
                &mut key.0,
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
