//! Zero-reparse scoped lint-level directive extraction directly over Rowan green trees
//! (`#[allow]`, `#[expect]`, `#[warn]`, `#[deny]`, `#[forbid]`).

use super::super::constants::{ERROR_LEVELS, SILENT_LEVELS, WARN_LEVEL};
use super::super::schemas;
use super::super::types::{DirectivePathBuf, GreenChild, GreenView};
use crate::domain::syntax::constants::WARNINGS;
use crate::domain::syntax::types::LexemeText;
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

/// Lookup result for a single-segment simple identifier path inside a lint attribute.
#[derive(Clone, Copy)]
enum SimplePathName<'ast> {
    /// Path is multi-segment, generic, or missing an identifier token.
    Absent,
    /// Matched single-segment identifier spelling.
    Found(LexemeText<'ast>),
}

/// Active traversal frame for single-loop scoped directive scanning.
struct DirectiveFrame<I> {
    /// Forward iterator over direct children of the enclosing green node.
    iter: I,
    /// Running byte offset of the next child element.
    cursor: Offset,
    /// Scope span owned by the enclosing green node.
    owner_span: ByteSpan,
}

/// Stateful collector extracting scoped lint directives with a reusable path buffer.
struct DirectiveCollector<'out> {
    /// Reusable lint-name path buffer cleared between directives.
    path_buf: DirectivePathBuf,
    /// Destination list of extracted scoped directives.
    out: &'out mut Vec<ScopedDirective>,
}

/// Extract a single-segment simple identifier text from a `PATH` green node (no `::` or generics).
fn simple_path_name(path: GreenView<'_>) -> SimplePathName<'_> {
    let mut seg = GreenLookup::Absent;
    for child in path.0.children() {
        match child {
            NodeOrToken::Node(node) => {
                let kind = schemas::raw_kind(node.kind().0);
                if kind == SyntaxKind::PATH_SEGMENT {
                    if matches!(seg, GreenLookup::Found(_)) {
                        return SimplePathName::Absent;
                    }
                    seg = GreenLookup::Found(GreenView(node));
                } else {
                    return SimplePathName::Absent;
                }
            }
            NodeOrToken::Token(tok) => {
                if !schemas::raw_kind(tok.kind().0).is_trivia() {
                    return SimplePathName::Absent;
                }
            }
        }
    }
    let GreenLookup::Found(seg_node) = seg else {
        return SimplePathName::Absent;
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
                    return SimplePathName::Absent;
                }
            }
            NodeOrToken::Token(tok) => {
                if !schemas::raw_kind(tok.kind().0).is_trivia() {
                    return SimplePathName::Absent;
                }
            }
        }
    }
    let GreenLookup::Found(name_node) = name_ref else {
        return SimplePathName::Absent;
    };
    for child in name_node.0.children() {
        if let NodeOrToken::Token(tok) = child
            && schemas::raw_kind(tok.kind().0) == SyntaxKind::IDENT
        {
            return SimplePathName::Found(LexemeText(tok.text()));
        }
    }
    SimplePathName::Absent
}

/// Map a simple Rust lint attribute name to its [`DirectiveEffect`].
#[inline]
fn classify_level(name: LexemeText<'_>) -> EffectMatch {
    if name.0 == SILENT_LEVELS[0] || name.0 == SILENT_LEVELS[1] {
        EffectMatch::Found(DirectiveEffect::Suppress)
    } else if name.0 == WARN_LEVEL {
        EffectMatch::Found(DirectiveEffect::Warn)
    } else if name.0 == ERROR_LEVELS[0] || name.0 == ERROR_LEVELS[1] {
        EffectMatch::Found(DirectiveEffect::Deny)
    } else {
        EffectMatch::None
    }
}

impl DirectiveCollector<'_> {
    /// Clear the reusable lint path buffer while bounding its retained heap capacity.
    #[inline]
    fn reset_path_buf(&mut self) {
        self.path_buf.0.clear();
        if self.path_buf.0.capacity() > 256_usize {
            self.path_buf.0.shrink_to(256_usize);
        }
    }

    /// Extract scoped directives from one `SyntaxKind::ATTR` green node without re-parsing.
    fn extract_attr(&mut self, attr: GreenView<'_>, scope: ByteSpan) {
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
        let (GreenLookup::Found(path_green), GreenLookup::Found(tt_green)) =
            (path_node, token_tree)
        else {
            return;
        };
        let SimplePathName::Found(head) = simple_path_name(path_green) else {
            return;
        };
        let EffectMatch::Found(effect) = classify_level(head) else {
            return;
        };
        self.reset_path_buf();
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
                if !self.path_buf.0.is_empty() {
                    let target = if self.path_buf.0.as_str() == WARNINGS {
                        self.reset_path_buf();
                        DirectiveTarget::AllWarnings
                    } else {
                        DirectiveTarget::Named(core::mem::take(&mut self.path_buf.0))
                    };
                    self.out.push(ScopedDirective {
                        scope,
                        target,
                        effect,
                    });
                }
            } else if matches!(
                kind,
                SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
            ) {
                self.path_buf.0.push_str(tok.text());
            } else {
                break;
            }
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
    let mut collector = DirectiveCollector {
        path_buf: DirectivePathBuf(String::with_capacity(64_usize)),
        out,
    };
    let mut stack = Vec::with_capacity(32_usize);
    stack.push(DirectiveFrame {
        iter: schemas::green_children(root),
        cursor: bom,
        owner_span: root_span,
    });
    while let Some(frame) = stack.last_mut() {
        let Some(child) = frame.iter.next() else {
            drop(stack.pop());
            continue;
        };
        let len = schemas::green_child_len(child);
        let child_start = frame.cursor;
        let child_end = Offset::from(u32::from(child_start).saturating_add(u32::from(len)));
        frame.cursor = child_end;
        let owner_span = frame.owner_span;
        if let GreenChild::Node { green, .. } = child {
            let kind = schemas::raw_kind(green.0.kind().0);
            if kind == SyntaxKind::ATTR {
                collector.extract_attr(green, owner_span);
            } else if schemas::is_leaf_kind(kind) == Flag::Lowered {
                stack.push(DirectiveFrame {
                    iter: schemas::green_children(green),
                    cursor: child_start,
                    owner_span: ByteSpan {
                        start: child_start,
                        end: child_end,
                    },
                });
            } else {
                // Leaf nodes contain no nested attributes.
            }
        }
    }
}
