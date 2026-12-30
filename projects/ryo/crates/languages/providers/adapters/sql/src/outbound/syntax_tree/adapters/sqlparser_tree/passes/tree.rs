//! Pure arena record lookup, child iteration, and empty storage helpers for `SqlTreeService`.

use super::super::schemas;
#[cfg(test)]
use super::super::types::Utf8IndexSteps;
use super::super::types::{
    FrameLeave, LineIndex, NodeLink, RecordLookup, SingleFieldMatch, SqlNode, SqlNodeRecord,
    SqlStorage, SqlTextBuffer, StructuralDepth,
};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::FieldCode;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, OperatorTag, SiblingEdges, WalkDecision,
};

/// Closed action after invoking `enter` or `enter_ancestor` on a SQL node.
pub(in super::super) enum SqlEnterStep {
    /// Descend into the node's children with updated structural depth and leave action.
    Descend {
        /// Balanced leave callback to invoke on exit.
        leave: FrameLeave,
        /// Updated structural-only ancestor nesting depth.
        depth: StructuralDepth,
    },
    /// Skip all descendants of this node.
    Skip,
}

/// Convert `WalkDecision` into a closed `SqlEnterStep` without mutating caller state in place.
#[inline]
pub(in super::super) const fn sql_decision_step(
    decision: WalkDecision,
    node: SqlNode,
    structural_only_depth: StructuralDepth,
) -> SqlEnterStep {
    match decision {
        WalkDecision::Descend => SqlEnterStep::Descend {
            leave: FrameLeave::Leave(node),
            depth: structural_only_depth,
        },
        WalkDecision::DescendStructuralOnly => SqlEnterStep::Descend {
            leave: FrameLeave::LeaveStructural(node),
            depth: StructuralDepth(structural_only_depth.0.saturating_add(1_usize)),
        },
        WalkDecision::SkipSubtree => SqlEnterStep::Skip,
    }
}

/// Construct an empty worker-local SQL parse arena.
pub(in super::super) fn empty_storage() -> SqlStorage {
    SqlStorage {
        nodes: Vec::new(),
        lexemes: Vec::new(),
        decoded_text: SqlTextBuffer(String::new()),
        line_index: LineIndex {
            lines: Vec::new(),
            utf8_col_bytes: Vec::new(),
            #[cfg(test)]
            utf8_index_steps: Utf8IndexSteps(0_usize),
        },
        diagnostics: Vec::new(),
    }
}

/// Build `NodeFacts` directly from one `SqlNodeRecord`.
#[inline]
pub(in super::super) fn record_facts(rec: &SqlNodeRecord) -> NodeFacts {
    let tag = match rec.operator {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    };
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(rec.kind)),
        field: rec.field,
        tag,
        span: rec.span,
    }
}

/// Retrieve a node record by dense `SqlNode` handle.
#[inline]
pub(in super::super) fn record(nodes: &[SqlNodeRecord], node: SqlNode) -> RecordLookup<'_> {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(rec) => RecordLookup::Found(rec),
        None => RecordLookup::Absent,
    }
}

/// Compute sibling boundary flags for `node`.
#[inline]
pub(in super::super) fn sibling_edges(nodes: &[SqlNodeRecord], node: SqlNode) -> SiblingEdges {
    let RecordLookup::Found(rec) = record(nodes, node) else {
        return SiblingEdges::Neither;
    };
    match (rec.prev_sibling, rec.next_sibling) {
        (NodeLink::None, NodeLink::None) => SiblingEdges::Neither,
        (NodeLink::None, NodeLink::Node(_)) => SiblingEdges::NoPrev,
        (NodeLink::Node(_), NodeLink::None) => SiblingEdges::NoNext,
        (NodeLink::Node(_), NodeLink::Node(_)) => SiblingEdges::Both,
    }
}

/// Append direct children of `node` in source order into `out`.
pub(in super::super) fn children(nodes: &[SqlNodeRecord], node: SqlNode, out: &mut Vec<SqlNode>) {
    let mut cursor = match record(nodes, node) {
        RecordLookup::Found(rec) => rec.first_child,
        RecordLookup::Absent => NodeLink::None,
    };
    while let NodeLink::Node(child) = cursor {
        out.push(child);
        cursor = match record(nodes, child) {
            RecordLookup::Found(rec) => rec.next_sibling,
            RecordLookup::Absent => NodeLink::None,
        };
    }
}

/// Append direct children of `node` matching `field` in source order into `out`.
pub(in super::super) fn field_children(
    nodes: &[SqlNodeRecord],
    node: SqlNode,
    field: FieldCode,
    out: &mut Vec<SqlNode>,
) {
    let mut cursor = match record(nodes, node) {
        RecordLookup::Found(rec) => rec.first_child,
        RecordLookup::Absent => NodeLink::None,
    };
    while let NodeLink::Node(child) = cursor {
        let RecordLookup::Found(rec) = record(nodes, child) else {
            break;
        };
        if rec.field == field {
            out.push(child);
        }
        cursor = rec.next_sibling;
    }
}

/// Look up the single direct child of `node` matching `field`.
pub(in super::super) fn field_child(
    nodes: &[SqlNodeRecord],
    node: SqlNode,
    field: FieldCode,
) -> FieldChild<SqlNode> {
    let mut matched = SingleFieldMatch::Absent;
    let mut cursor = match record(nodes, node) {
        RecordLookup::Found(rec) => rec.first_child,
        RecordLookup::Absent => NodeLink::None,
    };
    while let NodeLink::Node(child) = cursor {
        let RecordLookup::Found(rec) = record(nodes, child) else {
            break;
        };
        if rec.field == field {
            match matched {
                SingleFieldMatch::Absent => matched = SingleFieldMatch::Single(child),
                SingleFieldMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        cursor = rec.next_sibling;
    }
    match matched {
        SingleFieldMatch::Absent => FieldChild::Absent,
        SingleFieldMatch::Single(found) => FieldChild::Single(found),
    }
}
