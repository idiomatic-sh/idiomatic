//! Iterative O(V + E) Tarjan strongly-connected-components index for `cyclic(...)` predicates.

use super::super::errors::CompareExecError;
use super::super::schema::RelationTable;
use super::eval::{KeyCell, KeyCellOutcome, cell_to_key};
use rustc_hash::FxHashMap;
use ryo_language::Flag;

/// Explicit DFS stack frame for non-recursive Tarjan SCC traversal.
struct TarjanFrame {
    /// Current vertex index.
    node: usize,
    /// Next outgoing edge offset inside `adj[node]`.
    edge_pos: usize,
}

/// Directed adjacency list interned from a `RelationTable`.
struct DirectedGraph {
    /// Interned vertex key -> dense vertex index `0..adj.len()`.
    node_ids: FxHashMap<KeyCell, usize>,
    /// Outgoing adjacency list per dense vertex index.
    adj: Vec<Vec<usize>>,
    /// Direct self-loop flag per dense vertex index.
    self_loops: Vec<Flag>,
}

/// Intern all edges `(src_column, dst_column)` from `table` into a compact `DirectedGraph`.
fn build_directed_graph(
    table: &RelationTable,
    src_column: usize,
    dst_column: usize,
) -> Result<DirectedGraph, CompareExecError> {
    let mut node_ids: FxHashMap<KeyCell, usize> = FxHashMap::default();
    let mut adj: Vec<Vec<usize>> = Vec::new();
    let mut self_loops: Vec<Flag> = Vec::new();

    let intern = |key: KeyCell,
                  ids: &mut FxHashMap<KeyCell, usize>,
                  adj_list: &mut Vec<Vec<usize>>,
                  loops: &mut Vec<Flag>|
     -> usize {
        if let Some(&existing) = ids.get(&key) {
            existing
        } else {
            let next_id = adj_list.len();
            ids.extend([(key, next_id)]);
            adj_list.push(Vec::new());
            loops.push(Flag::Lowered);
            next_id
        }
    };

    for row in &table.rows {
        let Some(src_cell) = row.cells.get(src_column) else {
            return Err(CompareExecError::ColumnOutOfBounds);
        };
        let Some(dst_cell) = row.cells.get(dst_column) else {
            return Err(CompareExecError::ColumnOutOfBounds);
        };
        let (KeyCellOutcome::Cell(src_key), KeyCellOutcome::Cell(dst_key)) =
            (cell_to_key(src_cell), cell_to_key(dst_cell))
        else {
            continue;
        };
        let src_id = intern(src_key, &mut node_ids, &mut adj, &mut self_loops);
        let dst_id = intern(dst_key, &mut node_ids, &mut adj, &mut self_loops);
        if src_id == dst_id {
            if let Some(slot) = self_loops.get_mut(src_id) {
                *slot = Flag::Raised;
            }
        } else if let Some(neighbors) = adj.get_mut(src_id) {
            neighbors.push(dst_id);
        } else {
            // `src_id` is always in bounds by construction.
        }
    }

    Ok(DirectedGraph {
        node_ids,
        adj,
        self_loops,
    })
}

/// Mutable state for iterative Tarjan SCC computation.
struct TarjanState {
    /// One-based discovery timestamps (`0` means unvisited).
    disc: Vec<u32>,
    /// Lowest reachable discovery timestamp per vertex.
    low: Vec<u32>,
    /// Whether each vertex is currently on `tarjan_stack`.
    on_stack: Vec<Flag>,
    /// Assigned SCC identifier per vertex.
    scc_id: Vec<u32>,
    /// Vertex count per SCC identifier.
    scc_sizes: Vec<u32>,
    /// Active SCC candidate stack.
    tarjan_stack: Vec<usize>,
    /// Explicit call-frame stack replacing recursion.
    frames: Vec<TarjanFrame>,
    /// Monotonic discovery counter.
    next_disc: u32,
}

impl TarjanState {
    /// Initialize state for `node_count` vertices.
    fn new(node_count: usize) -> Self {
        Self {
            disc: vec![0_u32; node_count],
            low: vec![0_u32; node_count],
            on_stack: vec![Flag::Lowered; node_count],
            scc_id: vec![0_u32; node_count],
            scc_sizes: Vec::new(),
            tarjan_stack: Vec::with_capacity(node_count),
            frames: Vec::new(),
            next_disc: 0_u32,
        }
    }

    /// Push a newly discovered vertex onto both the Tarjan stack and explicit frame stack.
    fn visit_node(&mut self, node: usize) {
        self.next_disc += 1_u32;
        if let Some(slot) = self.disc.get_mut(node) {
            *slot = self.next_disc;
        }
        if let Some(slot) = self.low.get_mut(node) {
            *slot = self.next_disc;
        }
        if let Some(slot) = self.on_stack.get_mut(node) {
            *slot = Flag::Raised;
        }
        self.tarjan_stack.push(node);
        self.frames.push(TarjanFrame {
            node,
            edge_pos: 0_usize,
        });
    }

    /// Finalize a completed DFS vertex, popping a new SCC when `low == disc`.
    fn finish_node(&mut self, finished: usize) {
        let fin_low = self.low.get(finished).copied().unwrap_or(0_u32);
        let fin_disc = self.disc.get(finished).copied().unwrap_or(0_u32);
        if fin_low == fin_disc {
            let curr_scc = u32::try_from(self.scc_sizes.len()).unwrap_or(u32::MAX);
            let mut members = 0_u32;
            while let Some(member) = self.tarjan_stack.pop() {
                if let Some(slot) = self.on_stack.get_mut(member) {
                    *slot = Flag::Lowered;
                }
                if let Some(slot) = self.scc_id.get_mut(member) {
                    *slot = curr_scc;
                }
                members += 1_u32;
                if member == finished {
                    break;
                }
            }
            self.scc_sizes.push(members);
        }
        if let Some(parent) = self.frames.last() {
            let par_low = self.low.get(parent.node).copied().unwrap_or(u32::MAX);
            if fin_low < par_low
                && let Some(slot) = self.low.get_mut(parent.node)
            {
                *slot = fin_low;
            }
        }
    }
}

/// Precomputed strongly-connected-component index supporting O(1) `cyclic(from, to)` probes.
pub(super) struct SccIndex {
    /// Interned vertex key -> dense vertex index `0..node_count`.
    node_ids: FxHashMap<KeyCell, usize>,
    /// Strongly-connected-component ID per dense vertex index.
    scc_id: Box<[u32]>,
    /// Number of vertices belonging to each SCC ID.
    scc_sizes: Box<[u32]>,
    /// Whether each vertex has a direct self-loop edge `(v, v)`.
    self_loops: Box<[Flag]>,
}

impl SccIndex {
    /// Execute iterative Tarjan DFS starting at unvisited vertex `start`.
    fn run_tarjan_component(start: usize, adj: &[Vec<usize>], state: &mut TarjanState) {
        state.visit_node(start);
        while let Some(frame) = state.frames.last_mut() {
            let curr = frame.node;
            let pos = frame.edge_pos;
            let next_nbr = adj
                .get(curr)
                .and_then(|neighbors| neighbors.get(pos))
                .copied();
            if let Some(nbr) = next_nbr {
                frame.edge_pos += 1_usize;
                let nbr_disc = state.disc.get(nbr).copied().unwrap_or(0_u32);
                if nbr_disc == 0_u32 {
                    state.visit_node(nbr);
                } else if state.on_stack.get(nbr).copied() == Some(Flag::Raised) {
                    let curr_low = state.low.get(curr).copied().unwrap_or(u32::MAX);
                    if nbr_disc < curr_low
                        && let Some(slot) = state.low.get_mut(curr)
                    {
                        *slot = nbr_disc;
                    }
                } else {
                    // Cross-edge to an already-finalized SCC; ignore.
                }
            } else {
                if state.frames.pop().is_none() {
                    break;
                }
                state.finish_node(curr);
            }
        }
    }

    /// Build an SCC index in O(V + E) time and heap space without call-stack recursion.
    pub(super) fn build(
        table: &RelationTable,
        src_column: usize,
        dst_column: usize,
    ) -> Result<Self, CompareExecError> {
        let graph = build_directed_graph(table, src_column, dst_column)?;
        let node_count = graph.adj.len();
        let mut state = TarjanState::new(node_count);

        for start in 0_usize..node_count {
            if state.disc.get(start).copied().unwrap_or(0_u32) != 0_u32 {
                continue;
            }
            Self::run_tarjan_component(start, &graph.adj, &mut state);
        }

        Ok(Self {
            node_ids: graph.node_ids,
            scc_id: state.scc_id.into_boxed_slice(),
            scc_sizes: state.scc_sizes.into_boxed_slice(),
            self_loops: graph.self_loops.into_boxed_slice(),
        })
    }

    /// Test in O(1) whether `from` and `to` lie on a common directed cycle in this graph.
    pub(super) fn is_cyclic(&self, from: &KeyCell, to: &KeyCell) -> Flag {
        let (Some(&src_id), Some(&dst_id)) = (self.node_ids.get(from), self.node_ids.get(to))
        else {
            return Flag::Lowered;
        };
        let Some(&src_scc) = self.scc_id.get(src_id) else {
            return Flag::Lowered;
        };
        let Some(&dst_scc) = self.scc_id.get(dst_id) else {
            return Flag::Lowered;
        };
        if src_id != dst_id {
            return if src_scc == dst_scc {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        let scc_len = usize::try_from(src_scc)
            .ok()
            .and_then(|idx| self.scc_sizes.get(idx).copied())
            .unwrap_or(0_u32);
        if scc_len >= 2_u32 || self.self_loops.get(src_id).copied() == Some(Flag::Raised) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
