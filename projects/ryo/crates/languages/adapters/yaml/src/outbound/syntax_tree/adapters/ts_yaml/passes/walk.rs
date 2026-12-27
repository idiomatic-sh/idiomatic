//! Zero-allocation preorder `TreeCursor` traversal honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::TsYamlTreeService;
use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{
    CursorStep, FrameLeave, MappedNode, RootEntry, SiblingSeen, WalkFrame, WalkStep, YamlNode,
};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, OperatorTag, SiblingEdges, WalkDecision,
};
use ryo_language::{Flag, Instruments};
use tree_sitter::TreeCursor;

/// Bound zero-allocation preorder traversal session over `TsYamlTreeService` using `TreeCursor`.
pub(crate) struct TsYamlPreorderWalkService<'a, T, V> {
    /// Borrowed `tree-sitter-yaml` syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsYamlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

/// Advance `cursor` one raw step without touching visitor or stack state.
fn advance_cursor(cursor: &mut TreeCursor<'_>, step: &mut WalkStep) -> CursorStep {
    match *step {
        WalkStep::Descend => {
            if cursor.goto_first_child() {
                CursorStep::AtNode
            } else {
                *step = WalkStep::Advance;
                CursorStep::LeaveParent
            }
        }
        WalkStep::Advance => {
            if cursor.goto_next_sibling() {
                CursorStep::AtNode
            } else if cursor.goto_parent() {
                CursorStep::LeaveParent
            } else {
                CursorStep::Done
            }
        }
    }
}

impl<'tree, I, V> PreorderWalkServicePort
    for TsYamlPreorderWalkService<'_, TsYamlTreeService<'tree, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode<'tree>>,
{
    fn run(mut self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let RootEntry::Descend(root_leave) = self.enter_root(root)? else {
            return Ok(());
        };

        let mut cursor = root.inner.walk();
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(WalkFrame {
            leave: root_leave,
            seen_child: SiblingSeen::None,
        });
        let mut step = WalkStep::Descend;

        loop {
            match advance_cursor(&mut cursor, &mut step) {
                CursorStep::AtNode => {}
                CursorStep::LeaveParent => {
                    if let Some(WalkFrame {
                        leave: FrameLeave::Leave(leaving),
                        ..
                    }) = stack.pop()
                    {
                        self.visitor.leave(leaving);
                    }
                    if stack.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                CursorStep::Done => return Ok(()),
            }
            step = self.visit_cursor_node(&cursor, &mut stack)?;
        }
    }
}

impl<'tree, I, V> TsYamlPreorderWalkService<'_, TsYamlTreeService<'tree, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode<'tree>>,
{
    /// Dispatch the root node to `visitor` according to its `NodeInterest`.
    #[inline]
    fn enter_root(&mut self, root: YamlNode<'tree>) -> Result<RootEntry<'tree>, WalkError> {
        let root_bits = self.tree.kind_bits_of(root.inner);
        match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => Ok(RootEntry::Skip),
            NodeInterest::DescendOnly => Ok(RootEntry::Descend(FrameLeave::None)),
            NodeInterest::AncestorsOnly => {
                if self.visitor.enter_ancestor(root, root_bits)? == WalkDecision::Descend {
                    Ok(RootEntry::Descend(FrameLeave::Leave(root)))
                } else {
                    Ok(RootEntry::Skip)
                }
            }
            NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.facts_of(root))? == WalkDecision::Descend {
                    Ok(RootEntry::Descend(FrameLeave::Leave(root)))
                } else {
                    Ok(RootEntry::Skip)
                }
            }
        }
    }

    /// Process the current `TreeCursor` node and return the next traversal step.
    #[inline]
    fn visit_cursor_node(
        &mut self,
        cursor: &TreeCursor<'tree>,
        stack: &mut Vec<WalkFrame<'tree>>,
    ) -> Result<WalkStep, WalkError> {
        let tables = self.tree.tables();
        let ts_node = cursor.node();
        let kind_idx = usize::from(ts_node.kind_id());
        let Some(&MappedNode::Known(node_kind)) = tables.node_by_id.get(kind_idx) else {
            return Ok(WalkStep::Advance);
        };
        let has_prev = if let Some(parent_frame) = stack.last_mut() {
            let prev = parent_frame.seen_child;
            parent_frame.seen_child = SiblingSeen::Seen;
            prev
        } else {
            SiblingSeen::None
        };
        let bits = syntax_types::kind_bits(Kind::Node(node_kind));
        let leaf = match tables.leaf_by_id.get(kind_idx) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        };
        let interest = self.visitor.interest(bits);

        if interest == NodeInterest::SkipSubtree
            || (leaf == Flag::Raised
                && matches!(
                    interest,
                    NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                ))
        {
            return Ok(WalkStep::Advance);
        }
        if interest == NodeInterest::DescendOnly {
            stack.push(WalkFrame {
                leave: FrameLeave::None,
                seen_child: SiblingSeen::None,
            });
            return Ok(WalkStep::Descend);
        }

        let field = schemas::cursor_field_code(cursor, tables);
        let edges = match has_prev {
            SiblingSeen::None => SiblingEdges::NoPrev,
            SiblingSeen::Seen => SiblingEdges::Both,
        };
        let yaml_node = YamlNode {
            inner: ts_node,
            field,
            edges,
        };
        if interest == NodeInterest::AncestorsOnly {
            return if self.visitor.enter_ancestor(yaml_node, bits)? == WalkDecision::Descend {
                stack.push(WalkFrame {
                    leave: FrameLeave::Leave(yaml_node),
                    seen_child: SiblingSeen::None,
                });
                Ok(WalkStep::Descend)
            } else {
                Ok(WalkStep::Advance)
            };
        }
        let Ok(span) = schemas::checked_child_span(ts_node, self.tree.bom()) else {
            return Err(WalkError::Library);
        };
        let facts = NodeFacts {
            kind: bits,
            field,
            tag: OperatorTag::Absent,
            span,
        };
        if leaf == Flag::Raised {
            self.visitor.visit_leaf(yaml_node, facts)?;
            Ok(WalkStep::Advance)
        } else if self.visitor.enter(yaml_node, facts)? == WalkDecision::Descend {
            stack.push(WalkFrame {
                leave: FrameLeave::Leave(yaml_node),
                seen_child: SiblingSeen::None,
            });
            Ok(WalkStep::Descend)
        } else {
            Ok(WalkStep::Advance)
        }
    }
}
