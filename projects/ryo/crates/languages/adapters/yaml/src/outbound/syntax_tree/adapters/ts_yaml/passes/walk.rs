//! Zero-allocation preorder `TreeCursor` traversal honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::TsYamlTreeService;
use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{CursorStep, FrameLeave, MappedNode, RootEntry, WalkStep, YamlNode};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, OperatorTag, WalkDecision,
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

/// Dispatch the root node to `visitor` according to its `NodeInterest`.
#[inline]
fn enter_root<'tree, I, V>(
    tree: &TsYamlTreeService<'tree, I>,
    visitor: &mut V,
    root: YamlNode<'tree>,
) -> Result<RootEntry<'tree>, WalkError>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode<'tree>>,
{
    let root_bits = tree.kind_bits_of(root.inner);
    match visitor.interest(root_bits) {
        NodeInterest::SkipSubtree => Ok(RootEntry::Skip),
        NodeInterest::DescendOnly => Ok(RootEntry::Descend(FrameLeave::None)),
        NodeInterest::AncestorsOnly => {
            if visitor.enter_ancestor(root, root_bits)? == WalkDecision::Descend {
                Ok(RootEntry::Descend(FrameLeave::Leave(root)))
            } else {
                Ok(RootEntry::Skip)
            }
        }
        NodeInterest::Visit => {
            if visitor.enter(root, tree.facts_of(root))? == WalkDecision::Descend {
                Ok(RootEntry::Descend(FrameLeave::Leave(root)))
            } else {
                Ok(RootEntry::Skip)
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
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let RootEntry::Descend(root_leave) = enter_root(self.tree, self.visitor, root)? else {
            return Ok(());
        };

        let tables = self.tree.tables();
        let mut cursor = root.inner.walk();
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(root_leave);
        let mut step = WalkStep::Descend;

        loop {
            match advance_cursor(&mut cursor, &mut step) {
                CursorStep::AtNode => {}
                CursorStep::LeaveParent => {
                    if let Some(FrameLeave::Leave(leaving)) = stack.pop() {
                        self.visitor.leave(leaving);
                    }
                    if stack.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                CursorStep::Done => return Ok(()),
            }
            let ts_node = cursor.node();
            let kind_idx = usize::from(ts_node.kind_id());
            let Some(&MappedNode::Known(node_kind)) = tables.node_by_id.get(kind_idx) else {
                step = WalkStep::Advance;
                continue;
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
                step = WalkStep::Advance;
                continue;
            }
            if interest == NodeInterest::DescendOnly {
                stack.push(FrameLeave::None);
                step = WalkStep::Descend;
                continue;
            }

            let field = schemas::cursor_field_code(&cursor, tables);
            let yaml_node = YamlNode {
                inner: ts_node,
                field,
            };
            if interest == NodeInterest::AncestorsOnly {
                if self.visitor.enter_ancestor(yaml_node, bits)? == WalkDecision::Descend {
                    stack.push(FrameLeave::Leave(yaml_node));
                    step = WalkStep::Descend;
                } else {
                    step = WalkStep::Advance;
                }
                continue;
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
                step = WalkStep::Advance;
            } else if self.visitor.enter(yaml_node, facts)? == WalkDecision::Descend {
                stack.push(FrameLeave::Leave(yaml_node));
                step = WalkStep::Descend;
            } else {
                step = WalkStep::Advance;
            }
        }
    }
}
