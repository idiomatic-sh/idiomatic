//! Monotonic span-descent node locator for O(AST depth) semantic edge resolution.

use super::super::types::{AnnotationOrigin, ParentNode, PyNode, ScopedSpan, SpanKey};
use super::children;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{Flag, Offset};

/// Raw byte span of a main-file `PyNode`.
fn raw_span(node: PyNode<'_>, source_len: Offset) -> SpanKey {
    match node.parent {
        ParentNode::Root => SpanKey {
            start: Offset::from(0),
            end: source_len,
        },
        ParentNode::Node(_) => SpanKey::from(node.ast.range()),
    }
}

/// Locate the canonical `PyNode` at `target` in O(AST depth) via monotonic span descent.
pub(in super::super) fn node_by_span<'ast>(
    root: PyNode<'ast>,
    source_len: Offset,
    target: ScopedSpan,
    track_ancestors: Flag,
    ancestors: &mut Vec<PyNode<'ast>>,
) -> NodeLookup<PyNode<'ast>> {
    if target.origin != AnnotationOrigin::Main {
        return NodeLookup::Absent;
    }
    let anc_start = ancestors.len();
    let mut cur = root;
    let mut kids = Vec::with_capacity(16);
    loop {
        let cur_span = raw_span(cur, source_len);
        if cur.origin == target.origin && cur_span == target.span {
            // Descend past single-node wrappers sharing the exact span (e.g. `ExprStmt` -> `Name`)
            // only when a direct child has the exact same span and is the inner expression.
            kids.clear();
            children::push_children(cur, &mut kids);
            let mut deeper = None;
            for &ch in &kids {
                if ch.origin == target.origin
                    && raw_span(ch, source_len) == target.span
                    && matches!(
                        cur.ast,
                        AnyNodeRef::StmtExpr(_)
                            | AnyNodeRef::StmtAnnAssign(_)
                            | AnyNodeRef::ParameterWithDefault(_)
                    )
                {
                    deeper = Some(ch);
                    break;
                }
            }
            if let Some(next) = deeper {
                if track_ancestors == Flag::Raised {
                    ancestors.push(cur);
                }
                cur = next;
                continue;
            }
            return NodeLookup::Found(cur);
        }
        kids.clear();
        children::push_children(cur, &mut kids);
        let next_node = if kids.len() > 8 {
            let idx = kids.partition_point(|ch| {
                ch.origin == AnnotationOrigin::Main
                    && raw_span(*ch, source_len).end <= target.span.start
            });
            kids.get(idx).copied().filter(|ch| {
                if ch.origin != AnnotationOrigin::Main {
                    return false;
                }
                let child_span = raw_span(*ch, source_len);
                child_span.start <= target.span.start && target.span.end <= child_span.end
            })
        } else {
            kids.iter().copied().find(|ch| {
                if ch.origin != AnnotationOrigin::Main {
                    return false;
                }
                let child_span = raw_span(*ch, source_len);
                child_span.start <= target.span.start && target.span.end <= child_span.end
            })
        };
        let Some(next) = next_node else {
            ancestors.truncate(anc_start);
            return NodeLookup::Absent;
        };
        if track_ancestors == Flag::Raised {
            ancestors.push(cur);
        }
        cur = next;
    }
}
