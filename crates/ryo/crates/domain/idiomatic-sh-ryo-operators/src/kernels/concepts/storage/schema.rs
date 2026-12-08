//! Checked graph slots and strongly-connected component numbering.

use ryo_table::{CellWord, RowNumber, TableError};

/// A fault resolving input against the supplied table or addressing an inconsistent graph.
#[derive(Debug)]
pub(crate) enum GraphFault {
    /// A named source column was absent from the input shape.
    Table(TableError),
    /// The supplied rows or endpoint kinds are incompatible.
    ShapeMismatch,
}

/// Graph identity. Ordering is the order of raw endpoint words in build 139.
#[derive(Clone, Copy, Debug, Hash, Eq, Ord, PartialOrd, PartialEq)]
pub(crate) struct Vertex(pub CellWord);

/// A source vertex together with the row identifying its partition.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(crate) struct PartitionedVertex(pub RowNumber, pub Vertex);

/// A mark used by each component traversal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VisitMark {
    /// Node has not been seen in this pass.
    Clear,
    /// Node has been seen in this pass.
    Set,
}

/// Number of a source in this graph's reusable adjacency storage.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct NodeSlot(pub usize);

/// Read a numbered node in this graph.
pub(crate) fn read_slot<T>(values: &[T], slot: NodeSlot) -> Result<&T, GraphFault> {
    values.get(slot.0).ok_or(GraphFault::ShapeMismatch)
}

/// Update a numbered node in this graph.
pub(crate) fn write_slot<T>(values: &mut [T], slot: NodeSlot) -> Result<&mut T, GraphFault> {
    values.get_mut(slot.0).ok_or(GraphFault::ShapeMismatch)
}

use ryo_table::{ColumnRead, TableWrite};

/// Emit each node in a nontrivial component or with a self-edge exactly once.
pub(crate) fn emit(
    graph: &mut Components,
    from: &impl ColumnRead,
    to: &impl ColumnRead,
    last: Option<RowNumber>,
    writer: &mut impl TableWrite,
) -> Result<(), GraphFault> {
    graph.nodes.clear();
    graph.slots.clear();
    graph.cyclic.clear();
    let Some(last) = last else {
        return Ok(());
    };
    for row in (0..=u32::from(last)).map(RowNumber::from) {
        let origin = position(graph, Vertex(from.at(row)));
        let successor = position(graph, Vertex(to.at(row)));
        write_slot(&mut graph.forward, origin)?.push(successor);
        write_slot(&mut graph.reverse, successor)?.push(origin);
        if origin.0 == successor.0 {
            *write_slot(&mut graph.cyclic, origin)? = VisitMark::Set;
        }
    }
    graph.visited.clear();
    graph.visited.resize(graph.nodes.len(), VisitMark::Clear);
    mark_components(graph)?;
    graph
        .finish
        .retain(|slot| graph.cyclic.get(slot.0) == Some(&VisitMark::Set));
    graph
        .finish
        .sort_unstable_by_key(|slot| graph.nodes.get(slot.0));
    for &slot in &graph.finish {
        let word = read_slot(&graph.nodes, slot)?.0;
        writer.row(&[word, word]);
    }
    Ok(())
}
/// Offset of the next edge to visit in an adjacency list.
#[derive(Debug, Default)]
struct EdgeOffset(usize);

/// Paused explicit depth-first visit, with the next outgoing edge to inspect.
#[derive(Debug)]
pub(crate) struct Visit {
    /// Numbered node being visited.
    node: NodeSlot,
    /// Offset of its next outgoing edge.
    edge: EdgeOffset,
}

/// Both edge directions and the work arrays for iterative strongly connected components.
#[derive(Debug, Default)]
pub(crate) struct Components {
    /// Number assigned on the first occurrence of each word.
    pub slots: rustc_hash::FxHashMap<Vertex, NodeSlot>,
    /// Distinct original words in first-occurrence order.
    pub nodes: Vec<Vertex>,
    /// Outgoing numbered endpoints in input order.
    pub forward: Vec<Vec<NodeSlot>>,
    /// Incoming numbered endpoints in input order.
    pub reverse: Vec<Vec<NodeSlot>>,
    /// Reachable words already visited from the current origin.
    pub visited: Vec<VisitMark>,
    /// Nodes with self-loops or membership in nontrivial components.
    pub cyclic: Vec<VisitMark>,
    /// Nodes in forward traversal finishing order.
    pub finish: Vec<NodeSlot>,
    /// Paused DFS frames for the forward traversal.
    pub walk: Vec<Visit>,
    /// Numbered nodes remaining in the current reverse traversal.
    pub pending: Vec<NodeSlot>,
    /// Nodes reached in one strongly connected component.
    pub members: Vec<NodeSlot>,
}

/// Assign a number on the first sighting and reuse that slot's allocated edge lists.
fn position(graph: &mut Components, word: Vertex) -> NodeSlot {
    *graph.slots.entry(word).or_insert_with(|| {
        let index = graph.nodes.len();
        graph.nodes.push(word);
        graph.cyclic.push(VisitMark::Clear);
        for directed in [&mut graph.forward, &mut graph.reverse] {
            if let Some(edges) = directed.get_mut(index) {
                edges.clear();
            } else {
                directed.push(Vec::new());
            }
        }
        NodeSlot(index)
    })
}

/// Visit forward edges to obtain finishing order, then reverse edges to mark each component.
fn mark_components(graph: &mut Components) -> Result<(), GraphFault> {
    graph.finish.clear();
    graph.walk.clear();
    for root in (0..graph.nodes.len()).map(NodeSlot) {
        if *read_slot(&graph.visited, root)? == VisitMark::Set {
            continue;
        }
        *write_slot(&mut graph.visited, root)? = VisitMark::Set;
        graph.walk.push(Visit {
            node: root,
            edge: EdgeOffset::default(),
        });
        while let Some(top) = graph.walk.last_mut() {
            if let Some(&next) = read_slot(&graph.forward, top.node)?.get(top.edge.0) {
                top.edge.0 += 1;
                if *read_slot(&graph.visited, next)? == VisitMark::Clear {
                    *write_slot(&mut graph.visited, next)? = VisitMark::Set;
                    graph.walk.push(Visit {
                        node: next,
                        edge: EdgeOffset::default(),
                    });
                }
            } else {
                graph.finish.push(top.node);
                let _: Option<Visit> = graph.walk.pop();
            }
        }
    }
    graph.visited.fill(VisitMark::Clear);
    graph.pending.clear();
    for &root in graph.finish.iter().rev() {
        if *read_slot(&graph.visited, root)? == VisitMark::Set {
            continue;
        }
        *write_slot(&mut graph.visited, root)? = VisitMark::Set;
        graph.pending.push(root);
        graph.members.clear();
        while let Some(node) = graph.pending.pop() {
            graph.members.push(node);
            for &next in read_slot(&graph.reverse, node)? {
                if *read_slot(&graph.visited, next)? == VisitMark::Clear {
                    *write_slot(&mut graph.visited, next)? = VisitMark::Set;
                    graph.pending.push(next);
                }
            }
        }
        if graph.members.len() > 1 {
            for member in &graph.members {
                *write_slot(&mut graph.cyclic, *member)? = VisitMark::Set;
            }
        }
    }
    Ok(())
}
