//! Attribute decoration fact extraction (`DecorationTarget`, `DecorationArguments`, `DecorationItem`).

use super::super::constants::{PATH_SEPARATOR, RAW_PREFIX};
use super::super::schemas;
use super::super::types::{AttrKey, FactMiss, GreenView, PrefixLen};
use ra_ap_syntax::ast::{Attr, Expr, Meta, String as StringToken, TokenTree};
use ra_ap_syntax::{
    AstNode as _, AstToken as _, NodeOrToken, SyntaxElement, SyntaxKind, SyntaxNode, TextRange,
    TextSize,
};
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxFactBytes;
use ryo_language::{ByteSpan, Count, Flag, SyntaxProperty};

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
    /// Non-trivia elements inside a parenthesized token tree in reverse source order (without outer parens).
    children: Vec<SyntaxElement>,
    /// Length of the shared key buffer representing this frame's parent path prefix.
    prefix_len: PrefixLen,
}

/// State machine stepping across `::`-separated path segments inside an attribute member.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathStep {
    /// Expecting the first identifier or leading `::`.
    Start,
    /// Expecting `::` before the next segment.
    ColonFirst,
    /// Saw the first `:`; expecting an immediately adjacent second `:`.
    ColonSecond(TextSize),
    /// Saw `::`; expecting an identifier token.
    Segment,
}

/// Stateful collector extracting canonical `DecorationItem` entries from one attribute.
struct DecorationCollector {
    /// Shared hierarchical key buffer reused across nested token-tree frames.
    key: AttrKey,
    /// Collected canonical decoration items.
    items: Vec<SyntaxItem>,
}

impl DecorationCollector {
    /// Append optional literal payload into `self.key` and push one canonical `SyntaxItem`.
    fn push_leaf(&mut self, payload: AttrPayload<'_>, range: TextRange) -> Result<(), FactMiss> {
        if let AttrPayload::Literal(value) = payload {
            if !value.kind().is_literal()
                && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
            {
                return Err(FactMiss::Syntax);
            }
            if let Some(string) =
                StringToken::cast(value.as_token().ok_or(FactMiss::Syntax)?.clone())
            {
                self.key.0.push('=');
                let Ok(decoded) = string.value() else {
                    return Err(FactMiss::Syntax);
                };
                self.key.0.push_str(&decoded);
            }
        }
        self.items.push(SyntaxItem {
            key: SyntaxItemKey::Text(Box::from(self.key.0.as_str())),
            span: ByteSpan {
                start: u32::from(range.start()).into(),
                end: u32::from(range.end()).into(),
            },
        });
        Ok(())
    }

    /// Record one metadata item spanning `range` under the active `self.key` path.
    fn push_item_range(&mut self, range: TextRange) {
        self.items.push(SyntaxItem {
            key: SyntaxItemKey::Text(Box::from(self.key.0.as_str())),
            span: ByteSpan {
                start: u32::from(range.start()).into(),
                end: u32::from(range.end()).into(),
            },
        });
    }

    /// Append a normalized attribute path from a reversed slice (without trivia or `r#`) into `self.key`.
    fn append_path_key_rev(&mut self, parts: &[SyntaxElement]) -> Result<(), FactMiss> {
        let base_len = self.key.0.len();
        let mut step = PathStep::Start;
        for part in parts.iter().rev() {
            match step {
                PathStep::Start => {
                    if part.kind() == SyntaxKind::COLON {
                        step = PathStep::ColonSecond(part.text_range().end());
                    } else {
                        let word = part.as_token().ok_or(FactMiss::Syntax)?.text();
                        self.key
                            .0
                            .push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
                        step = PathStep::ColonFirst;
                    }
                }
                PathStep::ColonFirst => {
                    if part.kind() != SyntaxKind::COLON {
                        return Err(FactMiss::Syntax);
                    }
                    step = PathStep::ColonSecond(part.text_range().end());
                }
                PathStep::ColonSecond(first_end) => {
                    if part.kind() != SyntaxKind::COLON || part.text_range().start() != first_end {
                        return Err(FactMiss::Syntax);
                    }
                    self.key.0.push_str(PATH_SEPARATOR);
                    step = PathStep::Segment;
                }
                PathStep::Segment => {
                    let word = part.as_token().ok_or(FactMiss::Syntax)?.text();
                    self.key
                        .0
                        .push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
                    step = PathStep::ColonFirst;
                }
            }
        }
        if self.key.0.len() > base_len && step == PathStep::ColonFirst {
            Ok(())
        } else {
            Err(FactMiss::Syntax)
        }
    }

    /// Start index of the trailing comma-separated segment in a reversed `children` buffer.
    fn trailing_segment_start(children: &[SyntaxElement]) -> Count {
        for (idx, part) in children.iter().enumerate().rev() {
            if part.kind() == SyntaxKind::COMMA {
                return Count::from(idx.saturating_add(1_usize));
            }
        }
        Count::from(0_usize)
    }

    /// Extract non-trivia children inside a parenthesized token tree in reverse source order.
    fn collect_paren_children(node: &SyntaxNode) -> Result<Vec<SyntaxElement>, FactMiss> {
        let mut children: Vec<_> = node
            .children_with_tokens()
            .filter(|part| !part.kind().is_trivia())
            .collect();
        let [open, .., close] = children.as_slice() else {
            return Err(FactMiss::Syntax);
        };
        if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
            return Err(FactMiss::Syntax);
        }
        drop(children.pop());
        children.reverse();
        drop(children.pop());
        Ok(children)
    }

    /// Iteratively enumerate comma-separated metadata members inside an attribute token tree.
    fn collect_members(&mut self, tree: &TokenTree) -> Result<(), FactMiss> {
        let root_children = Self::collect_paren_children(tree.syntax())?;
        let mut stack = Vec::with_capacity(4_usize);
        stack.push(AttrFrame {
            children: root_children,
            prefix_len: PrefixLen(self.key.0.len()),
        });
        while let Some(frame) = stack.last_mut() {
            if frame.children.is_empty() {
                drop(stack.pop());
                continue;
            }
            let seg_start = usize::from(Self::trailing_segment_start(&frame.children));
            let next_len = seg_start.saturating_sub(1_usize);
            let prefix_len = frame.prefix_len.0;
            let Some(parts) = frame.children.get(seg_start..) else {
                frame.children.truncate(next_len);
                continue;
            };
            let (Some(last), Some(first)) = (parts.first(), parts.last()) else {
                frame.children.truncate(next_len);
                continue;
            };
            if parts.len() == 1
                && (first.kind().is_literal()
                    || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
            {
                frame.children.truncate(next_len);
                continue;
            }
            let range = first.text_range().cover(last.text_range());
            self.key.0.truncate(prefix_len);
            if self.key.0.capacity() > 512_usize && self.key.0.is_empty() {
                self.key.0.shrink_to(512_usize);
            }
            self.key.0.push('/');
            match parts {
                [value, eq, prefix @ ..] if eq.kind() == SyntaxKind::EQ => {
                    self.append_path_key_rev(prefix)?;
                    if !value.kind().is_literal()
                        && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
                    {
                        return Err(FactMiss::Syntax);
                    }
                    let is_string = value.kind() == SyntaxKind::STRING;
                    let last_idx = frame.children.len().saturating_sub(1_usize);
                    frame.children.swap(seg_start, last_idx);
                    let owned_val = frame.children.pop();
                    frame.children.truncate(next_len);
                    if is_string {
                        let Some(NodeOrToken::Token(tok)) = owned_val else {
                            return Err(FactMiss::Syntax);
                        };
                        if let Some(string) = StringToken::cast(tok) {
                            self.key.0.push('=');
                            let Ok(decoded) = string.value() else {
                                return Err(FactMiss::Syntax);
                            };
                            self.key.0.push_str(&decoded);
                        }
                    }
                    self.push_item_range(range);
                }
                [item, prefix @ ..] if item.kind() == SyntaxKind::TOKEN_TREE => {
                    self.append_path_key_rev(prefix)?;
                    let nested =
                        Self::collect_paren_children(item.as_node().ok_or(FactMiss::Syntax)?)?;
                    frame.children.truncate(next_len);
                    stack.push(AttrFrame {
                        children: nested,
                        prefix_len: PrefixLen(self.key.0.len()),
                    });
                }
                path => {
                    self.append_path_key_rev(path)?;
                    frame.children.truncate(next_len);
                    self.push_item_range(range);
                }
            }
        }
        Ok(())
    }
}

/// Extract textual `DecorationTarget` or `DecorationArguments` directly into `SyntaxFactBytes`.
pub(in super::super) fn decoration_fact_bytes(
    green: GreenView<'_>,
    property: SyntaxProperty,
) -> SyntaxFactBytes<'static> {
    if schemas::raw_kind(green.0.kind().0) != SyntaxKind::ATTR
        || schemas::has_syntax_error(green) == Flag::Raised
    {
        return SyntaxFactBytes::Absent;
    }
    let root = SyntaxNode::new_root(green.0.to_owned());
    let Some(attr) = Attr::cast(root) else {
        return SyntaxFactBytes::Absent;
    };
    if property == SyntaxProperty::DecorationTarget {
        attr.path().map_or(SyntaxFactBytes::Absent, |path| {
            SyntaxFactBytes::from(path.to_string())
        })
    } else if property == SyntaxProperty::DecorationArguments {
        attr.as_simple_call()
            .map_or(SyntaxFactBytes::Absent, |(_, args)| {
                SyntaxFactBytes::from(args.to_string())
            })
    } else {
        SyntaxFactBytes::Absent
    }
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
        let mut meta = attr.meta().ok_or(FactMiss::Syntax)?;
        if let Meta::UnsafeMeta(wrapper) = meta {
            meta = wrapper.meta().ok_or(FactMiss::Syntax)?;
        }
        let mut collector = DecorationCollector {
            key: AttrKey(String::with_capacity(64_usize)),
            items: Vec::with_capacity(4_usize),
        };
        for token in meta
            .path()
            .ok_or(FactMiss::Syntax)?
            .syntax()
            .descendants_with_tokens()
            .filter_map(NodeOrToken::into_token)
        {
            if !token.kind().is_trivia() {
                collector.key.0.push_str(
                    token
                        .text()
                        .strip_prefix(RAW_PREFIX)
                        .unwrap_or(token.text()),
                );
            }
        }
        match meta {
            Meta::TokenTreeMeta(list) => {
                collector.collect_members(&list.token_tree().ok_or(FactMiss::Syntax)?)?;
            }
            Meta::PathMeta(_) => {
                collector.push_leaf(AttrPayload::Path, attr.syntax().text_range())?;
            }
            Meta::KeyValueMeta(pair) => {
                let Expr::Literal(literal) = pair.expr().ok_or(FactMiss::Syntax)? else {
                    return Err(FactMiss::Syntax);
                };
                collector.push_leaf(
                    AttrPayload::Literal(&literal.token().into()),
                    attr.syntax().text_range(),
                )?;
            }
            Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => {
                return Err(FactMiss::Syntax);
            }
        }
        Ok(SyntaxValue::Items(collector.items.into_boxed_slice()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}
