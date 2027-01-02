//! Measured linear-array preorder traversal obeying `NodeInterest` and `WalkDecision`.

use super::interface::{FlatPreorderServicePort, SliceTreeServicePort};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use instrumentation::{Instruments, PointName};

/// Execute an iterative flat preorder walk over any [`SliceTreeServicePort`] into a
/// [`PreorderVisitorServicePort`], obeying `NodeInterest` and `WalkDecision`.
#[macro_export]
macro_rules! walk_flat_preorder {
    ($tree:expr, $visitor:expr) => {{
        let tree = $tree;
        let visitor = &mut *($visitor);
        let len = $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::node_count(tree).0;
        let mut leaves: ::std::vec::Vec<($crate::walk::concepts::flat_preorder::types::PreorderSubtreeEnd, _, $crate::Flag)> =
            ::std::vec::Vec::with_capacity(64_usize);
        let mut struct_depth = 0_usize;
        let mut idx = 0_usize;
        let mut outcome: ::core::result::Result<(), $crate::connection::errors::WalkError> =
            ::core::result::Result::Ok(());
        while idx < len || !leaves.is_empty() {
            if let ::core::option::Option::Some(&(end, _, _)) = leaves.last()
                && end.0 <= idx
            {
                if let ::core::option::Option::Some((_, node, structural)) = leaves.pop() {
                    if structural == $crate::Flag::Raised {
                        struct_depth = struct_depth.saturating_sub(1_usize);
                    }
                    $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::leave(visitor, node);
                }
                continue;
            }
            if idx >= len {
                break;
            }
            let flat_idx = $crate::walk::concepts::flat_preorder::types::PreorderNodeIndex(idx);
            let $crate::walk::concepts::flat_preorder::types::PreorderNodeEntry {
                kind,
                is_leaf,
                subtree_end,
            } = $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::flat_entry(tree, flat_idx);
            let end = subtree_end.0.clamp(idx.saturating_add(1_usize), len);
            let interest = if struct_depth > 0_usize {
                $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::structural_interest(visitor, kind)
            } else {
                $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::interest(visitor, kind)
            };
            let next_idx = match interest {
                $crate::walk::concepts::syntax_tree::schema::NodeInterest::SkipSubtree => {
                    ::core::result::Result::Ok(end)
                }
                $crate::walk::concepts::syntax_tree::schema::NodeInterest::DescendOnly => {
                    if is_leaf == $crate::Flag::Lowered {
                        ::core::result::Result::Ok(idx.saturating_add(1_usize))
                    } else {
                        ::core::result::Result::Ok(end)
                    }
                }
                $crate::walk::concepts::syntax_tree::schema::NodeInterest::AncestorsOnly
                    if is_leaf == $crate::Flag::Raised =>
                {
                    ::core::result::Result::Ok(end)
                }
                $crate::walk::concepts::syntax_tree::schema::NodeInterest::Visit
                    if is_leaf == $crate::Flag::Raised =>
                {
                    $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::make_node(tree, flat_idx)
                        .and_then(|node| {
                            let facts = $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::flat_node_facts(tree, node);
                            $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::visit_leaf(visitor, node, facts)?;
                            ::core::result::Result::Ok(end)
                        })
                }
                $crate::walk::concepts::syntax_tree::schema::NodeInterest::AncestorsOnly
                | $crate::walk::concepts::syntax_tree::schema::NodeInterest::Visit => {
                    $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::make_node(tree, flat_idx)
                        .and_then(|node| {
                            let decision = if interest
                                == $crate::walk::concepts::syntax_tree::schema::NodeInterest::AncestorsOnly
                            {
                                $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::enter_ancestor(visitor, node, kind)?
                            } else {
                                let facts = $crate::walk::concepts::flat_preorder::interface::SliceTreeServicePort::flat_node_facts(tree, node);
                                $crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort::enter(visitor, node, facts)?
                            };
                            match decision {
                                $crate::walk::concepts::syntax_tree::schema::WalkDecision::Descend => {
                                    leaves.push((
                                        $crate::walk::concepts::flat_preorder::types::PreorderSubtreeEnd(end),
                                        node,
                                        $crate::Flag::Lowered,
                                    ));
                                    ::core::result::Result::Ok(idx.saturating_add(1_usize))
                                }
                                $crate::walk::concepts::syntax_tree::schema::WalkDecision::DescendStructuralOnly => {
                                    struct_depth = struct_depth.saturating_add(1_usize);
                                    leaves.push((
                                        $crate::walk::concepts::flat_preorder::types::PreorderSubtreeEnd(end),
                                        node,
                                        $crate::Flag::Raised,
                                    ));
                                    ::core::result::Result::Ok(idx.saturating_add(1_usize))
                                }
                                $crate::walk::concepts::syntax_tree::schema::WalkDecision::SkipSubtree => {
                                    ::core::result::Result::Ok(end)
                                }
                            }
                        })
                }
            };
            match next_idx {
                ::core::result::Result::Ok(next) => idx = next,
                ::core::result::Result::Err(err) => {
                    outcome = ::core::result::Result::Err(err);
                    break;
                }
            }
        }
        outcome
    }};
}

/// Measured linear-array preorder traversal bound to one slice tree and engine visitor.
pub(super) struct FlatPreorderService<'a, I: Instruments, T: ?Sized, V> {
    /// Measurement kit bound at construction.
    instruments: I,
    /// Borrowed flat preorder tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, I: Instruments, T: ?Sized, V> FlatPreorderService<'a, I, T, V> {
    /// Bind the measurement kit, tree view, and visitor once at construction.
    pub(super) const fn new(instruments: I, tree: &'a T, visitor: &'a mut V) -> Self {
        Self {
            instruments,
            tree,
            visitor,
        }
    }
}

impl<I, T, V> FlatPreorderServicePort for FlatPreorderService<'_, I, T, V>
where
    I: Instruments,
    T: SliceTreeServicePort + ?Sized,
    V: PreorderVisitorServicePort<T::Node>,
{
    type Tree = T;

    fn walk(&mut self) -> Result<(), WalkError> {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FlatPreorderService.walk)
        )));
        let result = crate::walk_flat_preorder!(self.tree, self.visitor);
        self.instruments.leave(start, &[]);
        result
    }
}
