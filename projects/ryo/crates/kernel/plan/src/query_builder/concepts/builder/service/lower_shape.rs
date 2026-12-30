//! Iterative `Shape -> StructuralMatch` lowering and flat capture pre-allocation.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::{
    LexicalTest, LineEdgeAxis, NodeTest, QueryCaptureName, QueryEdgeKeySpec, Shape,
};
use super::super::types::{
    AnchorRole, BuilderPendingEdge, BuilderTextSlice, ExportedSlot, FrameEdges, NextStep,
    PendingChild, PendingLineEdge, RefScanWork, ScopedMode, SlotTable,
};
use super::{lower_filters, lower_tests};
use crate::pattern_plan::types::{
    EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, StructuralEdge, StructuralMatch,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;
use std::mem;

/// Check whether `property` is legally indexable for an explicit `QueryEdgeKeySpec::By`.
const fn is_indexable_key_property(property: MatchProperty) -> ScopedMode {
    match property {
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex
        | MatchProperty::Fact(
            SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingId
            | SyntaxProperty::ScopeId
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ConstantKey,
        ) => ScopedMode::Unscoped,
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => ScopedMode::Scoped,
    }
}

impl<'a> SlotTable<'a> {
    /// Pre-allocate dense slots for all inline `Join` and explicit `QueryEdgeKeySpec::By` captures across `root`.
    pub(super) fn preallocate_shape_refs(&mut self, root: &'a Shape) {
        let mut work = Vec::with_capacity(8_usize);
        work.push(RefScanWork::Shape(root));
        while let Some(item) = work.pop() {
            match item {
                RefScanWork::Shape(shape) => match shape {
                    Shape::Node(anchor) => {
                        work.push(RefScanWork::ContextEdges(anchor.node_edges.as_slice()));
                        work.push(RefScanWork::NodeTests(anchor.node_tests.as_slice()));
                    }
                    Shape::Element(anchor) => {
                        work.push(RefScanWork::ContextEdges(anchor.element_edges.as_slice()));
                        work.push(RefScanWork::NodeTests(anchor.element_tests.as_slice()));
                    }
                    Shape::Token(anchor) => {
                        work.push(RefScanWork::ContextEdges(anchor.token_edges.as_slice()));
                        work.push(RefScanWork::LexTests(anchor.token_tests.as_slice()));
                    }
                    Shape::File(anchor) => {
                        work.push(RefScanWork::ContextEdges(anchor.edges.as_slice()));
                    }
                    Shape::Line(anchor) => work.push(RefScanWork::Line(anchor.as_ref())),
                },
                RefScanWork::Line(anchor) => {
                    work.push(RefScanWork::LineEdges(anchor.edges.as_slice()));
                    work.push(RefScanWork::LexTests(anchor.tests.as_slice()));
                }
                RefScanWork::NodeTests(slice) => {
                    if let Some((first, rest)) = slice.split_first() {
                        if !rest.is_empty() {
                            work.push(RefScanWork::NodeTests(rest));
                        }
                        if let NodeTest::Join { other, .. } = first {
                            self.record_slot(BuilderTextSlice(other.as_ref()));
                        }
                    }
                }
                RefScanWork::LexTests(slice) => {
                    if let Some((first, rest)) = slice.split_first() {
                        if !rest.is_empty() {
                            work.push(RefScanWork::LexTests(rest));
                        }
                        if let LexicalTest::Join { other, .. } = first {
                            self.record_slot(BuilderTextSlice(other.as_ref()));
                        }
                    }
                }
                RefScanWork::ContextEdges(slice) => {
                    if let Some((first, rest)) = slice.split_first() {
                        if !rest.is_empty() {
                            work.push(RefScanWork::ContextEdges(rest));
                        }
                        if let QueryEdgeKeySpec::By { sibling, owner, .. } = &first.key {
                            self.record_slot(BuilderTextSlice(sibling.as_ref()));
                            self.record_slot(BuilderTextSlice(owner.as_ref()));
                        }
                        work.push(RefScanWork::Shape(&first.target));
                    }
                }
                RefScanWork::LineEdges(slice) => {
                    if let Some((first, rest)) = slice.split_first() {
                        if !rest.is_empty() {
                            work.push(RefScanWork::LineEdges(rest));
                        }
                        work.push(RefScanWork::Line(first.target.as_ref()));
                    }
                }
            }
        }
    }

    /// Finalize one lowered `ContextEdge` against its target `StructuralMatch` in O(1) time.
    fn finish_context_edge(
        &mut self,
        meta: BuilderPendingEdge<'_>,
        target: StructuralMatch,
        child_exported: ExportedSlot,
    ) -> Result<StructuralEdge, QueryBuildError> {
        if matches!(
            meta.navigation,
            Navigation::Declaration | Navigation::Shadowed
        ) && (target.element != MatchElement::Node || !matches!(meta.through, EdgePath::Direct))
        {
            return Err(QueryBuildError::InvalidStructure);
        }
        if meta.scoped == ScopedMode::Scoped {
            if let ExportedSlot::Slot(slot) = child_exported {
                return match self.names.get(slot.0) {
                    Some(word) => Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        word.as_ref(),
                    ))),
                    None => Err(QueryBuildError::InvalidStructure),
                };
            }
            self.pop_visible_to(meta.visible_mark);
        }
        let key = match meta.key {
            QueryEdgeKeySpec::Auto => EdgeKey::Unkeyed,
            QueryEdgeKeySpec::By {
                sibling,
                owner,
                property,
            } => {
                if !matches!(meta.navigation, Navigation::After | Navigation::Before) {
                    return Err(QueryBuildError::InvalidStructure);
                }
                let prop = lower_filters::lower_property(*property);
                if is_indexable_key_property(prop) != ScopedMode::Unscoped {
                    return Err(QueryBuildError::InvalidExpression);
                }
                let Some(&sib_slot) = self.index_by_name.get(&BuilderTextSlice(sibling.as_ref()))
                else {
                    return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        sibling.as_ref(),
                    )));
                };
                let Some(&own_slot) = self.index_by_name.get(&BuilderTextSlice(owner.as_ref()))
                else {
                    return Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        owner.as_ref(),
                    )));
                };
                EdgeKey::Equal {
                    sibling: sib_slot,
                    owner: own_slot,
                    property: prop,
                }
            }
        };
        Ok(StructuralEdge {
            navigation: meta.navigation,
            through: meta.through,
            seal: meta.seal,
            key,
            target,
        })
    }

    /// Finalize one lowered `LineEdge` against its target `StructuralMatch` in O(1) time.
    fn finish_line_edge(
        &mut self,
        meta: PendingLineEdge,
        target: StructuralMatch,
        child_exported: ExportedSlot,
    ) -> Result<StructuralEdge, QueryBuildError> {
        if meta.scoped == ScopedMode::Scoped {
            if let ExportedSlot::Slot(slot) = child_exported {
                return match self.names.get(slot.0) {
                    Some(word) => Err(QueryBuildError::UnboundCapture(QueryCaptureName::from(
                        word.as_ref(),
                    ))),
                    None => Err(QueryBuildError::InvalidStructure),
                };
            }
            self.pop_visible_to(meta.visible_mark);
        }
        Ok(StructuralEdge {
            navigation: meta.navigation,
            through: EdgePath::Direct,
            seal: meta.seal,
            key: EdgeKey::Unkeyed,
            target,
        })
    }

    /// Iteratively lower a typed root `Shape` into a `StructuralMatch` with O(1) per-edge scope checks.
    pub(super) fn lower_shape_tree(
        &mut self,
        root: &'a Shape,
    ) -> Result<StructuralMatch, QueryBuildError> {
        let first = self.init_shape_frame(root, AnchorRole::Root)?;
        let mut stack = vec![first];
        loop {
            let step = {
                let Some(frame) = stack.last_mut() else {
                    return Err(QueryBuildError::InvalidStructure);
                };
                match frame.edges {
                    FrameEdges::Context(edges) => {
                        if let Some(edge) = edges.get(frame.next_edge.0) {
                            frame.next_edge.0 += 1_usize;
                            let meta =
                                lower_tests::prepare_context_edge(frame.shape.element, edge, self)?;
                            frame.pending = PendingChild::Context(meta);
                            NextStep::DescendShape(&edge.target)
                        } else {
                            NextStep::FinishFrame
                        }
                    }
                    FrameEdges::Line(edges) => {
                        if let Some(edge) = edges.get(frame.next_edge.0) {
                            frame.next_edge.0 += 1_usize;
                            let navigation = match edge.axis {
                                LineEdgeAxis::Prev => Navigation::Prev,
                                LineEdgeAxis::Next => Navigation::Next,
                            };
                            let lowered = lower_tests::lower_seal(edge.seal);
                            frame.pending = PendingChild::Line(PendingLineEdge {
                                navigation,
                                seal: lowered.seal,
                                scoped: lowered.scoped,
                                visible_mark: Count(self.visible_undo.len()),
                            });
                            NextStep::DescendLine(&edge.target)
                        } else {
                            NextStep::FinishFrame
                        }
                    }
                }
            };
            match step {
                NextStep::DescendShape(child) => {
                    stack.push(self.init_shape_frame(child, AnchorRole::Nested)?);
                }
                NextStep::DescendLine(child) => {
                    stack.push(self.init_line_frame(child, AnchorRole::Nested)?);
                }
                NextStep::FinishFrame => {
                    let Some(finished) = stack.pop() else {
                        return Err(QueryBuildError::InvalidStructure);
                    };
                    let Some(parent) = stack.last_mut() else {
                        return Ok(finished.shape);
                    };
                    let child_exported = finished.exported_slot;
                    let edge = match mem::replace(&mut parent.pending, PendingChild::Idle) {
                        PendingChild::Context(meta) => {
                            let unscoped = meta.scoped == ScopedMode::Unscoped;
                            let built =
                                self.finish_context_edge(meta, finished.shape, child_exported)?;
                            if unscoped && parent.exported_slot == ExportedSlot::None {
                                parent.exported_slot = child_exported;
                            }
                            built
                        }
                        PendingChild::Line(meta) => {
                            let unscoped = meta.scoped == ScopedMode::Unscoped;
                            let built =
                                self.finish_line_edge(meta, finished.shape, child_exported)?;
                            if unscoped && parent.exported_slot == ExportedSlot::None {
                                parent.exported_slot = child_exported;
                            }
                            built
                        }
                        PendingChild::Idle => return Err(QueryBuildError::InvalidStructure),
                    };
                    parent.shape.edges.push(edge);
                }
            }
        }
    }
}
