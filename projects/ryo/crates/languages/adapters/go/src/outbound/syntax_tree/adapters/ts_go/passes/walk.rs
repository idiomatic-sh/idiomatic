//! Zero-allocation preorder `TreeCursor` traversal honoring `NodeInterest` and `enter_ancestor`.

use super::super::adapter::TsGoTreeService;
use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{CursorStep, FrameLeave, GoNode, MappedNode, MappedTsField, WalkStep};
use super::{children, tokens};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::num::NonZeroUsize;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Bound zero-allocation preorder traversal session over `TsGoTreeService` using `tree_sitter::TreeCursor`.
pub(crate) struct TsGoPreorderWalkService<'a, T, V> {
    /// Borrowed `tree-sitter-go` syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsGoPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, F, S, V> PreorderWalkServicePort
    for TsGoPreorderWalkService<'_, TsGoTreeService<'ast, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<GoNode<'ast>>,
{
    fn run(mut self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let root_bits = self.tree.kind_bits_of(root.inner);
        let root_leave = match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly => {
                if self.visitor.enter_ancestor(root, root_bits)? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
            NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.facts_of(root))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };

        let mut cursor = root.inner.walk();
        let mut op_cursor = root.inner.walk();
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(root_leave);
        let mut step = WalkStep::Descend;
        let comment_id = self.tree.tables().comment_kind_id.0;

        loop {
            match children::advance_cursor(&mut cursor, &mut step) {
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
            let raw_id = ts_node.kind_id();
            if !ts_node.is_named() || raw_id == comment_id {
                step = WalkStep::Advance;
                continue;
            }
            let field_id = cursor
                .field_id()
                .map_or(MappedTsField::Absent, MappedTsField::Present);
            step = self.visit_cursor_node(ts_node, raw_id, field_id, &mut op_cursor, &mut stack)?;
        }
    }
}

impl<'ast, I, F, S, V> TsGoPreorderWalkService<'_, TsGoTreeService<'ast, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<GoNode<'ast>>,
{
    /// Process one named non-comment `TreeCursor` node and return the next traversal step.
    #[inline]
    fn visit_cursor_node(
        &mut self,
        ts_node: TsNode<'ast>,
        raw_id: u16,
        field_id: MappedTsField,
        op_cursor: &mut TreeCursor<'ast>,
        stack: &mut Vec<FrameLeave<'ast>>,
    ) -> Result<WalkStep, WalkError> {
        let tables = self.tree.tables();
        let kind_idx = usize::from(raw_id);
        let Some(&MappedNode::Known(node_kind)) = tables.node_by_id.get(kind_idx) else {
            return Ok(WalkStep::Advance);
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
            stack.push(FrameLeave::None);
            return Ok(WalkStep::Descend);
        }

        let field = match field_id {
            MappedTsField::Present(fid) => tables
                .field_by_ts_id
                .get(NonZeroUsize::from(fid).get())
                .copied()
                .unwrap_or(FieldCode::NO_FIELD),
            MappedTsField::Absent => FieldCode::NO_FIELD,
        };
        let go_node = GoNode {
            inner: ts_node,
            field,
        };
        if interest == NodeInterest::AncestorsOnly {
            return if self.visitor.enter_ancestor(go_node, bits)? == WalkDecision::Descend {
                stack.push(FrameLeave::Leave(go_node));
                Ok(WalkStep::Descend)
            } else {
                Ok(WalkStep::Advance)
            };
        }
        let Ok(span) = schemas::checked_node_span(ts_node, self.tree.bom()) else {
            return Err(WalkError::Library);
        };
        let facts = NodeFacts {
            kind: bits,
            field,
            tag: tokens::operator_tag(ts_node, tables, op_cursor),
            span,
        };
        if leaf == Flag::Raised {
            self.visitor.visit_leaf(go_node, facts)?;
            Ok(WalkStep::Advance)
        } else if self.visitor.enter(go_node, facts)? == WalkDecision::Descend {
            stack.push(FrameLeave::Leave(go_node));
            Ok(WalkStep::Descend)
        } else {
            Ok(WalkStep::Advance)
        }
    }
}
