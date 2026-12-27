//! Zero-reparse scoped lint-level directive extraction directly over Rowan green trees
//! (`#[allow]`, `#[expect]`, `#[warn]`, `#[deny]`, `#[forbid]`).

use super::super::constants::{ERROR_LEVELS, SILENT_LEVELS, WARN_LEVEL};
use super::super::schemas;
use super::super::types::GreenView;
use crate::domain::syntax::constants::WARNINGS;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, ScopedDirective,
};
use ryo_language::{ByteSpan, Flag, Offset};

/// Outcome of classifying the simple attribute call head (`allow`/`expect`/`warn`/`deny`/`forbid`).
#[derive(Clone, Copy)]
enum EffectMatch {
    /// Attribute head does not match a recognized lint-level directive.
    None,
    /// Attribute head maps to a scoped directive effect.
    Found(DirectiveEffect),
}

/// Lookup result for one direct child green node.
#[derive(Clone, Copy)]
enum GreenLookup<'ast> {
    /// Matching direct child green node was found.
    Found(GreenView<'ast>),
    /// No matching direct child green node exists.
    Absent,
}

/// Extract a single-segment simple identifier text from a `PATH` green node (no `::` or generics).
fn simple_path_name(path: GreenView<'_>) -> &str {
    let mut seg = GreenLookup::Absent;
    for child in path.0.children() {
        match child {
            NodeOrToken::Node(node) => {
                let kind = schemas::raw_kind(node.kind().0);
                if kind == SyntaxKind::PATH_SEGMENT {
                    if matches!(seg, GreenLookup::Found(_)) {
                        return "";
                    }
                    seg = GreenLookup::Found(GreenView(node));
                } else {
                    return "";
                }
            }
            NodeOrToken::Token(tok) => {
                if !schemas::raw_kind(tok.kind().0).is_trivia() {
                    return "";
                }
            }
        }
    }
    let GreenLookup::Found(seg_node) = seg else {
        return "";
    };
    let mut name_ref = GreenLookup::Absent;
    for child in seg_node.0.children() {
        match child {
            NodeOrToken::Node(node) => {
                if schemas::raw_kind(node.kind().0) == SyntaxKind::NAME_REF
                    && matches!(name_ref, GreenLookup::Absent)
                {
                    name_ref = GreenLookup::Found(GreenView(node));
                } else {
                    return "";
                }
            }
            NodeOrToken::Token(tok) => {
                if !schemas::raw_kind(tok.kind().0).is_trivia() {
                    return "";
                }
            }
        }
    }
    let GreenLookup::Found(name_node) = name_ref else {
        return "";
    };
    for child in name_node.0.children() {
        if let NodeOrToken::Token(tok) = child
            && schemas::raw_kind(tok.kind().0) == SyntaxKind::IDENT
        {
            return tok.text();
        }
    }
    ""
}

/// Map a simple Rust lint attribute name to its [`DirectiveEffect`].
#[inline]
fn classify_level(name: &str) -> EffectMatch {
    if name == SILENT_LEVELS[0] || name == SILENT_LEVELS[1] {
        EffectMatch::Found(DirectiveEffect::Suppress)
    } else if name == WARN_LEVEL {
        EffectMatch::Found(DirectiveEffect::Warn)
    } else if name == ERROR_LEVELS[0] || name == ERROR_LEVELS[1] {
        EffectMatch::Found(DirectiveEffect::Deny)
    } else {
        EffectMatch::None
    }
}

/// Extract scoped directives from one `SyntaxKind::ATTR` green node without re-parsing.
fn extract_attr(
    attr: GreenView<'_>,
    scope: ByteSpan,
    path_buf: &mut String,
    out: &mut Vec<ScopedDirective>,
) {
    let mut meta = GreenLookup::Absent;
    for child in attr.0.children() {
        if let NodeOrToken::Node(node) = child
            && schemas::raw_kind(node.kind().0) == SyntaxKind::TOKEN_TREE_META
        {
            meta = GreenLookup::Found(GreenView(node));
            break;
        }
    }
    let GreenLookup::Found(meta_node) = meta else {
        return;
    };
    let mut path_node = GreenLookup::Absent;
    let mut token_tree = GreenLookup::Absent;
    for child in meta_node.0.children() {
        match child {
            NodeOrToken::Node(node) => {
                let kind = schemas::raw_kind(node.kind().0);
                if kind == SyntaxKind::PATH {
                    path_node = GreenLookup::Found(GreenView(node));
                } else if kind == SyntaxKind::TOKEN_TREE {
                    token_tree = GreenLookup::Found(GreenView(node));
                } else {
                    // Other meta children.
                }
            }
            NodeOrToken::Token(tok) => {
                if schemas::raw_kind(tok.kind().0) == SyntaxKind::EQ {
                    return;
                }
            }
        }
    }
    let (GreenLookup::Found(path_green), GreenLookup::Found(tt_green)) = (path_node, token_tree)
    else {
        return;
    };
    let EffectMatch::Found(effect) = classify_level(simple_path_name(path_green)) else {
        return;
    };
    path_buf.clear();
    if path_buf.capacity() > 256_usize {
        path_buf.shrink_to(256_usize);
    }
    let mut saw_lparen = Flag::Lowered;
    for item in tt_green.0.children() {
        let NodeOrToken::Token(tok) = item else {
            break;
        };
        let kind = schemas::raw_kind(tok.kind().0);
        if kind.is_trivia() {
            continue;
        }
        if saw_lparen == Flag::Lowered {
            if kind == SyntaxKind::L_PAREN {
                saw_lparen = Flag::Raised;
                continue;
            }
            return;
        }
        if matches!(kind, SyntaxKind::COMMA | SyntaxKind::R_PAREN) {
            if !path_buf.is_empty() {
                let target = if path_buf.as_str() == WARNINGS {
                    path_buf.clear();
                    DirectiveTarget::AllWarnings
                } else {
                    DirectiveTarget::Named(core::mem::take(path_buf))
                };
                out.push(ScopedDirective {
                    scope,
                    target,
                    effect,
                });
            }
        } else if matches!(
            kind,
            SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
        ) {
            path_buf.push_str(tok.text());
        } else {
            break;
        }
    }
}

/// Walk the already-parsed Rowan green tree iteratively and collect all scoped lint directives.
pub(in super::super) fn collect_scoped_directives(
    root: GreenView<'_>,
    bom: Offset,
    out: &mut Vec<ScopedDirective>,
) {
    out.clear();
    let root_span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(u32::from(bom).saturating_add(u32::from(root.0.text_len()))),
    };
    let mut path_buf = String::with_capacity(64_usize);
    let mut stack = Vec::with_capacity(32_usize);
    stack.push((root, bom, root_span));
    while let Some((node, child_start, owner_span)) = stack.pop() {
        let mut cursor = u32::from(child_start);
        let push_base = stack.len();
        for child in node.0.children() {
            let len = u32::from(child.text_len());
            if let NodeOrToken::Node(green) = child {
                let kind = schemas::raw_kind(green.kind().0);
                if kind == SyntaxKind::ATTR {
                    extract_attr(GreenView(green), owner_span, &mut path_buf, out);
                } else if schemas::is_leaf_kind(kind) == Flag::Lowered {
                    let child_span = ByteSpan {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    };
                    stack.push((GreenView(green), Offset::from(cursor), child_span));
                } else {
                    // Leaf nodes contain no nested attributes.
                }
            }
            cursor = cursor.saturating_add(len);
        }
        if stack.len() > push_base.saturating_add(1_usize)
            && let Some(pushed) = stack.get_mut(push_base..)
        {
            pushed.reverse();
        }
    }
}
