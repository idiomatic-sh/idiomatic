//! Stack-independent iterative `Drop` and `Clone` implementations for `ExpandedPattern`.

use super::steps::{build_expanded_clone_frame, finish_expanded_clone_frame};
use super::{ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern};
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, NodeProperty, PatternPath, Quantifier, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Non-recursive metadata of one `ExpandedEdge` preserved across iterative cloning.
struct ExpandedEdgeHeader {
    /// Concrete navigation axis.
    axis: ExpandedAxis,
    /// Wrapper or stop-kind path.
    through: PatternPath,
    /// Edge quantifier.
    seal: Quantifier,
    /// Optional sibling key.
    key: EdgeKeySpec,
}

/// Deferred assembly frame for iterative `ExpandedPattern::clone`.
pub(super) struct ExpandedBuildFrame {
    /// Cloned explicit capture names.
    binds: Vec<WordText>,
    /// Cloned self-match aliases.
    self_aliases: Vec<WordText>,
    /// Cloned head selector.
    head: ExpandedHead,
    /// Element class.
    class: ElementClass,
    /// Cloned spatial filter.
    spatial: WrittenSpatialFilter,
    /// Cloned node-local properties.
    properties: Vec<NodeProperty>,
    /// Cloned non-recursive edge headers.
    edge_headers: Vec<ExpandedEdgeHeader>,
}

impl ExpandedBuildFrame {
    /// Capture non-recursive fields and edge headers of `pat`.
    pub(super) fn from_pattern(pat: &ExpandedPattern) -> Self {
        let edge_headers: Vec<ExpandedEdgeHeader> = pat
            .edges
            .iter()
            .map(|edge| ExpandedEdgeHeader {
                axis: edge.axis.clone(),
                through: edge.through.clone(),
                seal: edge.seal,
                key: edge.key.clone(),
            })
            .collect();
        Self {
            binds: Vec::from(pat.binds.as_slice()),
            self_aliases: Vec::from(pat.self_aliases.as_slice()),
            head: pat.head.clone(),
            class: pat.class,
            spatial: pat.spatial.clone(),
            properties: Vec::from(pat.properties.as_slice()),
            edge_headers,
        }
    }

    /// Reassemble one `ExpandedPattern` by draining its child targets from `results`.
    pub(super) fn finish_into(self, results: &mut Vec<ExpandedPattern>) -> ExpandedPattern {
        let start = results.len().saturating_sub(self.edge_headers.len());
        let mut drained = results.drain(start..);
        let mut edges = Vec::with_capacity(self.edge_headers.len());
        for header in self.edge_headers {
            if let Some(target) = drained.next() {
                edges.push(ExpandedEdge {
                    axis: header.axis,
                    through: header.through,
                    seal: header.seal,
                    key: header.key,
                    target,
                });
            }
        }
        ExpandedPattern {
            binds: self.binds,
            self_aliases: self.self_aliases,
            head: self.head,
            class: self.class,
            spatial: self.spatial,
            properties: self.properties,
            edges,
        }
    }
}

/// Worklist step for iterative `ExpandedPattern::clone`.
enum ExpandedCloneStep<'a> {
    /// Enter `ExpandedPattern`, schedule children, and push assembly frame.
    Enter(&'a ExpandedPattern),
    /// Pop child targets from `results` and assemble `ExpandedPattern`.
    Finish(ExpandedBuildFrame),
}

/// Clone non-recursive fields of a leaf `ExpandedPattern` with no child edges.
fn clone_expanded_leaf(pat: &ExpandedPattern) -> ExpandedPattern {
    ExpandedPattern {
        binds: Vec::from(pat.binds.as_slice()),
        self_aliases: Vec::from(pat.self_aliases.as_slice()),
        head: pat.head.clone(),
        class: pat.class,
        spatial: pat.spatial.clone(),
        properties: Vec::from(pat.properties.as_slice()),
        edges: Vec::new(),
    }
}

impl Clone for ExpandedPattern {
    fn clone(&self) -> Self {
        if self.edges.is_empty() {
            return clone_expanded_leaf(self);
        }
        let mut work = Vec::with_capacity(8_usize);
        work.push(ExpandedCloneStep::Enter(self));
        let mut results: Vec<Self> = Vec::with_capacity(8_usize);
        while let Some(step) = work.pop() {
            match step {
                ExpandedCloneStep::Enter(pat) => {
                    let frame = build_expanded_clone_frame(pat);
                    work.push(ExpandedCloneStep::Finish(frame));
                    work.extend(
                        pat.edges
                            .iter()
                            .rev()
                            .map(|edge| ExpandedCloneStep::Enter(&edge.target)),
                    );
                }
                ExpandedCloneStep::Finish(frame) => {
                    let built = finish_expanded_clone_frame(frame, &mut results);
                    results.push(built);
                }
            }
        }
        results.pop().unwrap_or_else(|| clone_expanded_leaf(self))
    }
}

impl Drop for ExpandedPattern {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack: Vec<ExpandedEdge> = Vec::with_capacity(self.edges.len());
        stack.append(&mut self.edges);
        while let Some(mut edge) = stack.pop() {
            stack.append(&mut edge.target.edges);
        }
    }
}
