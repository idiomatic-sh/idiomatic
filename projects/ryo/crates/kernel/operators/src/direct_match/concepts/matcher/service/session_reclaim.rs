//! Session teardown reclamation returning lifetime-free scratch buffers back to `scratch_home`.

use super::super::constants::{DESC_MAP_RETAIN_CAP, DESC_RECYCLE_SLOTS_CAP, SCRATCH_RETAIN_CAP};
use super::super::interface::MatcherServicePort;
use super::super::schema::{RecycledDescSlot, RecycledEdgeList};
use super::MatcherSessionService;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use std::mem;

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Clear, capacity-cap, and harvest lifetime-free descendant cache buffers back into bounded pools.
    fn reclaim_desc_pools(&mut self) {
        let home = &mut *self.scratch_home;
        let desc_index = &mut self.state.desc_index;
        home.desc_recycled_slots = mem::take(&mut desc_index.recycled_slots);
        for slot in desc_index.slots.drain(..) {
            if home.desc_recycled_slots.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            let mut recycled = RecycledDescSlot {
                anc_pool: slot.anc_pool,
                owner_lookup: slot.owner_lookup,
                cand_abs_anc_counts: slot.cand_abs_anc_counts,
                owner_abs_anc_counts: slot.owner_abs_anc_counts,
                buckets: slot.buckets,
                bucket_preorder: slot.bucket_preorder,
                bucket_mst_starts: slot.bucket_mst_starts,
            };
            recycled.anc_pool.clear();
            if recycled.anc_pool.capacity() > SCRATCH_RETAIN_CAP {
                recycled.anc_pool.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.owner_lookup.clear();
            if recycled.owner_lookup.capacity() > DESC_MAP_RETAIN_CAP {
                recycled.owner_lookup.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            recycled.cand_abs_anc_counts.clear();
            if recycled.cand_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.cand_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.owner_abs_anc_counts.clear();
            if recycled.owner_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.owner_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.buckets.clear();
            if recycled.buckets.capacity() > DESC_MAP_RETAIN_CAP {
                recycled.buckets.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            recycled.bucket_preorder.clear();
            if recycled.bucket_preorder.capacity() > SCRATCH_RETAIN_CAP {
                recycled.bucket_preorder.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.bucket_mst_starts.clear();
            if recycled.bucket_mst_starts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.bucket_mst_starts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            home.desc_recycled_slots.push(recycled);
        }
        home.desc_recycled_edge_lists = mem::take(&mut desc_index.recycled_edge_lists);
        for mut list in desc_index.edge_lists.drain(..) {
            if home.desc_recycled_edge_lists.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            if list.root_to_entry.capacity() == 0 && list.depth_counts.is_empty() {
                continue;
            }
            list.root_to_entry.clear();
            if list.root_to_entry.capacity() > DESC_MAP_RETAIN_CAP {
                list.root_to_entry.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            list.depth_counts.clear();
            home.desc_recycled_edge_lists.push(RecycledEdgeList {
                root_to_entry: list.root_to_entry,
                depth_counts: list.depth_counts,
            });
        }
        home.desc_recycled_stop_vecs = mem::take(&mut desc_index.recycled_stop_vecs);
        for mut stop_cache in desc_index.stop_caches.drain(..) {
            if home.desc_recycled_stop_vecs.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            stop_cache.stops.clear();
            if stop_cache.stops.capacity() > SCRATCH_RETAIN_CAP {
                stop_cache.stops.shrink_to(SCRATCH_RETAIN_CAP);
            }
            home.desc_recycled_stop_vecs.push(stop_cache.stops);
        }
    }

    /// Reclaim lifetime-free buffers from `self.state` back into `self.scratch_home` with bounded caps.
    pub(super) fn reclaim_session_scratch(&mut self) {
        let home = &mut *self.scratch_home;
        let state = &mut self.state;
        mem::swap(&mut home.root_tokens, &mut state.root_tokens);
        mem::swap(&mut home.toks_buf, &mut state.toks_buf);
        mem::swap(&mut home.field_counts, &mut state.field_counts);
        mem::swap(&mut home.snap_ends, &mut state.snap_ends);
        mem::swap(&mut home.key_stack, &mut state.key_stack);
        mem::swap(&mut home.anc_pool, &mut state.anc_pool);
        mem::swap(&mut home.anc_query_counts, &mut state.anc_query_counts);
        mem::swap(&mut home.anc_query_save, &mut state.anc_query_save);
        mem::swap(&mut home.tuple_buf, &mut state.tuple_buf);
        mem::swap(&mut home.anc_probe_memo, &mut state.anc_probe_memo);
        mem::swap(&mut home.anc_chain_memo, &mut state.anc_chain_memo);
        mem::swap(&mut home.sem_neg_memo, &mut state.sem_neg_memo);
        for ((bucket_home, entries), slot) in home
            .sibling_buckets
            .iter_mut()
            .zip(&mut home.sibling_bucket_entries)
            .zip(&mut state.sibling_index.slots)
        {
            mem::swap(bucket_home, &mut slot.buckets);
            mem::swap(entries, &mut slot.bucket_entries);
        }
        mem::swap(
            &mut home.sibling_build_links,
            &mut state.sibling_index.build_links,
        );
        mem::swap(
            &mut home.sibling_build_heads,
            &mut state.sibling_index.build_heads,
        );
        mem::swap(&mut home.desc_free_slots, &mut state.desc_index.free_slots);
        mem::swap(
            &mut home.desc_slot_lookup,
            &mut state.desc_index.slot_lookup,
        );
        mem::swap(
            &mut home.desc_stop_node_lookup,
            &mut state.desc_index.stop_node_lookup,
        );
        mem::swap(
            &mut home.desc_stop_cache_lookup,
            &mut state.desc_index.stop_cache_lookup,
        );
        mem::swap(
            &mut home.desc_build_abs_counts,
            &mut state.desc_index.build_abs_counts,
        );
        mem::swap(
            &mut home.desc_build_frame_abs,
            &mut state.desc_index.build_frame_abs,
        );
        mem::swap(
            &mut home.desc_build_links,
            &mut state.desc_index.build_links,
        );
        mem::swap(
            &mut home.desc_build_multi_heads,
            &mut state.desc_index.build_multi_heads,
        );
        self.reclaim_desc_pools();
        self.scratch_home.clear_and_cap_vectors();
        self.scratch_home.clear_and_cap_maps();
    }
}
