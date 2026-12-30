//! Iterative O(V + E) single-loop Tarjan strongly-connected-components index for `cyclic(...)`.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::RelationSet;
use super::super::super::ir::schema::{
    ColumnIndex, DiscoveryTime, EdgePos, NodeId, SccId, SccSize,
};
use super::super::types::{
    DirectedEdge, DirectedGraph, KeyCell, KeyCellOutcome, NextTarjanDfs, SccIndex, TarjanFrame,
    TarjanState, TarjanStep,
};
use super::ops;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;

/// Intern dense vertices and build a flat-scattered directed adjacency list from `table`.
fn build_directed_graph(
    table: &RelationSet,
    src_column: ColumnIndex,
    dst_column: ColumnIndex,
) -> Result<DirectedGraph, CompareExecError> {
    let mut node_ids: FxHashMap<KeyCell, NodeId> =
        FxHashMap::with_capacity_and_hasher(table.rows.len(), FxBuildHasher);
    let mut self_loops: Vec<Flag> = Vec::with_capacity(table.rows.len());
    let mut edges: Vec<DirectedEdge> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let Some(src_cell) = row.cells.get(src_column.0) else {
            return Err(CompareExecError::ColumnOutOfBounds);
        };
        let Some(dst_cell) = row.cells.get(dst_column.0) else {
            return Err(CompareExecError::ColumnOutOfBounds);
        };
        let (KeyCellOutcome::Cell(src_key), KeyCellOutcome::Cell(dst_key)) = (
            ops::cell_to_key_cell(src_cell),
            ops::cell_to_key_cell(dst_cell),
        ) else {
            continue;
        };
        let src_id = if let Some(&existing) = node_ids.get(&src_key) {
            existing
        } else {
            let next_id = NodeId(self_loops.len());
            node_ids.extend([(src_key, next_id)]);
            self_loops.push(Flag::Lowered);
            next_id
        };
        let dst_id = if let Some(&existing) = node_ids.get(&dst_key) {
            existing
        } else {
            let next_id = NodeId(self_loops.len());
            node_ids.extend([(dst_key, next_id)]);
            self_loops.push(Flag::Lowered);
            next_id
        };
        if src_id == dst_id {
            if let Some(slot) = self_loops.get_mut(src_id.0) {
                *slot = Flag::Raised;
            }
        } else {
            edges.push(DirectedEdge {
                src: src_id,
                dst: dst_id,
            });
        }
    }
    let mut adj: Vec<Vec<NodeId>> = vec![Vec::new(); self_loops.len()];
    for edge in edges {
        if let Some(neighbors) = adj.get_mut(edge.src.0) {
            neighbors.push(edge.dst);
        }
    }
    Ok(DirectedGraph {
        node_ids,
        adj,
        self_loops,
    })
}

impl TarjanState {
    /// Push one newly discovered vertex onto Tarjan's stack and explicit DFS frame list.
    fn visit_node(&mut self, node: NodeId) {
        self.next_disc = DiscoveryTime(self.next_disc.0.saturating_add(1_u32));
        if let Some(slot) = self.disc.get_mut(node.0) {
            *slot = self.next_disc;
        }
        if let Some(slot) = self.low.get_mut(node.0) {
            *slot = self.next_disc;
        }
        if let Some(slot) = self.on_stack.get_mut(node.0) {
            *slot = Flag::Raised;
        }
        self.tarjan_stack.push(node);
        self.frames.push(TarjanFrame {
            node,
            edge_pos: EdgePos(0_usize),
        });
    }

    /// Advance one outgoing edge or finalize one completed DFS frame.
    fn step_dfs(&mut self, adj: &[Vec<NodeId>]) -> Result<NextTarjanDfs, CompareExecError> {
        let Some(frame) = self.frames.last_mut() else {
            if self.next_root.0 >= adj.len() {
                return Ok(NextTarjanDfs::Done);
            }
            let root = self.next_root;
            self.next_root = NodeId(root.0 + 1_usize);
            if !matches!(self.disc.get(root.0), Some(&disc) if disc.0 != 0_u32) {
                self.visit_node(root);
            }
            return Ok(NextTarjanDfs::Continue(TarjanStep::Dfs));
        };
        let curr = frame.node;
        let pos = frame.edge_pos;
        let next_nbr = adj
            .get(curr.0)
            .and_then(|neighbors| neighbors.get(pos.0))
            .copied();
        if let Some(nbr) = next_nbr {
            frame.edge_pos = EdgePos(pos.0 + 1_usize);
            let Some(&nbr_disc) = self.disc.get(nbr.0) else {
                return Ok(NextTarjanDfs::Continue(TarjanStep::Dfs));
            };
            if nbr_disc.0 == 0_u32 {
                self.visit_node(nbr);
            } else if self.on_stack.get(nbr.0).copied() == Some(Flag::Raised) {
                if let Some(slot) = self.low.get_mut(curr.0)
                    && nbr_disc < *slot
                {
                    *slot = nbr_disc;
                }
            } else {
                // Cross-edge to an already-finalized SCC; ignore.
            }
            return Ok(NextTarjanDfs::Continue(TarjanStep::Dfs));
        }
        drop(self.frames.pop());
        let (Some(&fin_low), Some(&fin_disc)) = (self.low.get(curr.0), self.disc.get(curr.0))
        else {
            return Ok(NextTarjanDfs::Continue(TarjanStep::Dfs));
        };
        if fin_low == fin_disc {
            let curr_scc = match u32::try_from(self.scc_sizes.len()) {
                Ok(id) => SccId(id),
                Err(_) => return Err(CompareExecError::JoinExplosion),
            };
            Ok(NextTarjanDfs::Continue(TarjanStep::PopScc {
                root: curr,
                fin_low,
                scc_id: curr_scc,
                members: SccSize(0_u32),
            }))
        } else {
            if let Some(parent) = self.frames.last()
                && let Some(slot) = self.low.get_mut(parent.node.0)
                && fin_low < *slot
            {
                *slot = fin_low;
            }
            Ok(NextTarjanDfs::Continue(TarjanStep::Dfs))
        }
    }
}

/// Build an `SccIndex` in O(V + E) using a single non-recursive Tarjan state machine loop.
pub(super) fn build_scc_index(
    table: &RelationSet,
    src_column: ColumnIndex,
    dst_column: ColumnIndex,
) -> Result<SccIndex, CompareExecError> {
    let graph = build_directed_graph(table, src_column, dst_column)?;
    let node_count = graph.adj.len();
    let mut state = TarjanState {
        disc: vec![DiscoveryTime(0_u32); node_count],
        low: vec![DiscoveryTime(0_u32); node_count],
        on_stack: vec![Flag::Lowered; node_count],
        scc_id: vec![SccId(0_u32); node_count],
        scc_sizes: Vec::new(),
        tarjan_stack: Vec::with_capacity(node_count),
        frames: Vec::new(),
        next_disc: DiscoveryTime(0_u32),
        next_root: NodeId(0_usize),
    };
    let mut step = TarjanStep::Dfs;
    loop {
        match step {
            TarjanStep::PopScc {
                root,
                fin_low,
                scc_id,
                members,
            } => {
                let Some(member) = state.tarjan_stack.pop() else {
                    state.scc_sizes.push(members);
                    step = TarjanStep::Dfs;
                    continue;
                };
                if let Some(slot) = state.on_stack.get_mut(member.0) {
                    *slot = Flag::Lowered;
                }
                if let Some(slot) = state.scc_id.get_mut(member.0) {
                    *slot = scc_id;
                }
                let next_members = SccSize(members.0.saturating_add(1_u32));
                if member == root {
                    state.scc_sizes.push(next_members);
                    if let Some(parent) = state.frames.last()
                        && let Some(slot) = state.low.get_mut(parent.node.0)
                        && fin_low < *slot
                    {
                        *slot = fin_low;
                    }
                    step = TarjanStep::Dfs;
                } else {
                    step = TarjanStep::PopScc {
                        root,
                        fin_low,
                        scc_id,
                        members: next_members,
                    };
                }
            }
            TarjanStep::Dfs => match state.step_dfs(graph.adj.as_slice())? {
                NextTarjanDfs::Continue(next) => step = next,
                NextTarjanDfs::Done => break,
            },
        }
    }
    Ok(SccIndex {
        node_ids: graph.node_ids,
        scc_id: state.scc_id.into_boxed_slice(),
        scc_sizes: state.scc_sizes.into_boxed_slice(),
        self_loops: graph.self_loops.into_boxed_slice(),
    })
}

/// Probe whether `from` and `to` lie on a directed cycle in O(1).
pub(super) fn query_cycle(index: &SccIndex, from: &KeyCell, to: &KeyCell) -> Flag {
    let (Some(&src_id), Some(&dst_id)) = (index.node_ids.get(from), index.node_ids.get(to)) else {
        return Flag::Lowered;
    };
    let Some(&src_scc) = index.scc_id.get(src_id.0) else {
        return Flag::Lowered;
    };
    let Some(&dst_scc) = index.scc_id.get(dst_id.0) else {
        return Flag::Lowered;
    };
    if src_id != dst_id {
        return if src_scc == dst_scc {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    let scc_len = match usize::try_from(src_scc.0) {
        Ok(idx) => match index.scc_sizes.get(idx) {
            Some(&size) => size.0,
            None => 0_u32,
        },
        Err(_) => 0_u32,
    };
    if scc_len >= 2_u32 || index.self_loops.get(src_id.0).copied() == Some(Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
