//! O(1) keyed sibling hash index (`eval_keyed`).

use super::MatcherSessionService;
use super::{cache, keyed_extract, local};
use super::super::constants::{SMALL_CACHED_LIMIT, SMALL_UNCACHED_LIMIT};
use super::super::interface::MatcherServicePort;
use super::super::types::{
    ActiveKeyFilter, AxisSession, AxisStep, CachedDirectItem, CandFound, DirectItemsMode,
    DirectItemsSlot, EndFrame, HashedKey, MatchFlow, MatchKeyProbe, OwnedItems, RootNode,
    SiblingBucket, SiblingIndexTag, SingleBucketHit, SlotLookup, SlotSelect, SmallKeyedArgs, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, KeyOrderGuard, SibAxisData, SibKeyMode,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Navigation;
use std::mem;

fn restore_items<N>(
    slot: &mut DirectItemsSlot<N>,
    owned: &mut OwnedItems<N>,
    parent: AncestorFrame<N>,
    mode: DirectItemsMode,
    sorted_by_start: Flag,
) {
    if let OwnedItems::Taken(items) = mem::replace(owned, OwnedItems::Borrowed) {
        slot.owner = RootNode::Bound(parent.node);
        slot.mode = mode;
        slot.sorted_by_start = sorted_by_start;
        slot.items = items;
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    pub(super) fn eval_keyed(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        parent: AncestorFrame<T::Node>,
        sidx: Count,
        opos: Count,
        spec: &SibAxisData,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let (sibling, owner_slot, property, key_is_root, cacheable) = match spec.key_mode {
            SibKeyMode::KeyedRoot {
                sibling,
                owner,
                property,
                cacheable,
            } => (sibling, owner, property, true, cacheable == AncScope::Track),
            SibKeyMode::KeyedNested {
                sibling,
                owner,
                property,
                cacheable,
            } => (sibling, owner, property, false, cacheable == AncScope::Track),
            SibKeyMode::Unkeyed => return self.finish_axis(run, sess, AxisStep::More),
        };
        let SlotLookup::Found(ob) = self.state.find_slot(owner_slot) else {
            return Err(WalkError::Library);
        };
        let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
        let reverse_last = spec.nav == Navigation::After && sess.exec() == AxisExec::CollectLast;
        let n_items = self.state.direct_items.slots[sidx.0].items.len();
        if n_items == 0
            || (is_child_nav
                && key_is_root
                && spec.order_guard == KeyOrderGuard::AfterOwnerStart
                && n_items <= 1)
            || (!is_child_nav
                && ((spec.nav == Navigation::After && opos.0 == 0)
                    || (spec.nav == Navigation::Before && opos.0 + 1 >= n_items)))
        {
            return self.finish_axis(run, sess, AxisStep::More);
        }
        let tag = SiblingIndexTag {
            owner: RootNode::Bound(parent.node),
            edge: spec.edge_id,
            mode: self.state.direct_items.slots[sidx.0].mode,
        };
        if key_is_root && cacheable && n_items <= SMALL_CACHED_LIMIT {
            return self.eval_keyed_small_cached(
                run,
                spec,
                SmallKeyedArgs {
                    parent,
                    sidx,
                    opos,
                    n_items: Count(n_items),
                    tag,
                    sibling,
                    ob,
                    property,
                    reverse_last: if reverse_last {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    },
                },
                sess,
            );
        }
        let MatchKeyProbe::Present(wanted_hash) =
            self.eval_key_hash(run.step.source, ob, property)?
        else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        if !is_child_nav && n_items <= SMALL_UNCACHED_LIMIT {
            return self.eval_keyed_small_uncached(
                run,
                spec,
                SmallKeyedArgs {
                    parent,
                    sidx,
                    opos,
                    n_items: Count(n_items),
                    tag,
                    sibling,
                    ob,
                    property,
                    reverse_last: if reverse_last {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    },
                },
                wanted_hash,
                if key_is_root {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                sess,
            );
        }

        let mut owned = OwnedItems::Borrowed;
        let saved_mode = self.state.direct_items.slots[sidx.0].mode;
        let saved_sorted = self.state.direct_items.slots[sidx.0].sorted_by_start;
        let sel = if cacheable {
            self.state.sibling_index.select(tag)
        } else {
            let idx = self.state.sibling_index.next_evict;
            self.state.sibling_index.active = idx;
            SlotSelect {
                idx,
                hit: Flag::Lowered,
            }
        };
        let kslot = sel.idx.0;
        if !cacheable || sel.hit == Flag::Lowered {
            let items = mem::take(&mut self.state.direct_items.slots[sidx.0].items);
            self.state.direct_items.slots[sidx.0].owner = RootNode::Unset;
            let idx_slot = &mut self.state.sibling_index.slots[kslot];
            idx_slot.tag = if cacheable {
                tag
            } else {
                cache::empty_sibling_tag()
            };
            idx_slot.buckets.clear();
            idx_slot.wildcards.clear();
            idx_slot.item_hashes.clear();
            let (skip_first, skip_last) = (
                spec.nav == Navigation::Before,
                spec.nav == Navigation::After,
            );
            let last_idx = items.len().saturating_sub(1);
            for (idx, &it) in items.iter().enumerate() {
                if (skip_first && idx == 0) || (skip_last && idx == last_idx) {
                    continue;
                }
                if let Navigation::Field(req_field) = spec.nav
                    && !matches!(it, CachedDirectItem::Node { facts, .. } if facts.field == req_field)
                {
                    continue;
                }
                let CandFound::Found(c) = it.into_cand(parent, spec.element) else {
                    continue;
                };
                if local::cand_matches_kind(c, &spec.kinds) == Flag::Lowered {
                    continue;
                }
                if key_is_root {
                    let sb = local::make_bound_slot(sibling, c);
                    if let MatchKeyProbe::Present(kh) =
                        self.eval_key_hash(run.step.source, sb, property)?
                    {
                        keyed_extract::record_key_hash(
                            &mut self.state.sibling_index.slots[kslot],
                            kh,
                            Count(idx),
                        );
                    }
                } else {
                    let saved = self.state.slots.len();
                    let depth = self.state.cont_depth.0;
                    self.state.set_reg(sess.dst, c);
                    self.state.conts[depth] = EndFrame::CollectKeys {
                        base_slot_len: Count(saved),
                        sibling,
                        property,
                        idx: Count(idx),
                    };
                    self.state.cont_end_pc[depth] = sess.end_pc;
                    self.state.cont_depth = Count(depth + 1);
                    match self.exec_ops(run, sess.sub_pc)? {
                        MatchFlow::Continue | MatchFlow::Stop => {}
                    }
                    self.state.cont_depth = Count(depth);
                    self.state.slots.truncate(saved);
                }
            }
            owned = OwnedItems::Taken(items);
        }
        let order_ok = |it: CachedDirectItem<T::Node>| {
            if spec.order_guard != KeyOrderGuard::AfterOwnerStart {
                return true;
            }
            if key_is_root {
                it.start_offset() > ob.start
            } else {
                it.end_offset() > ob.start
            }
        };
        let dir = |i: Count, sl: &[CachedDirectItem<T::Node>]| match spec.nav {
            Navigation::After => i.0 < opos.0,
            Navigation::Before => i.0 > opos.0,
            _ => order_ok(sl[i.0]),
        };
        if let HashedKey::Hash(hv) = wanted_hash
            && self.state.sibling_index.slots[kslot].wildcards.is_empty()
        {
            let sl = match &owned {
                OwnedItems::Taken(v) => v.as_slice(),
                OwnedItems::Borrowed => self.state.direct_items.slots[sidx.0].items.as_slice(),
            };
            let single_hit = match self.state.sibling_index.slots[kslot].buckets.get(&hv) {
                None => SingleBucketHit::Miss,
                Some(SiblingBucket::One(c)) => {
                    if dir(*c, sl) {
                        SingleBucketHit::One(*c)
                    } else {
                        SingleBucketHit::Miss
                    }
                }
                Some(SiblingBucket::Many(_)) => SingleBucketHit::Multi,
            };
            if !matches!(single_hit, SingleBucketHit::Multi) {
                restore_items(
                    &mut self.state.direct_items.slots[sidx.0],
                    &mut owned,
                    parent,
                    saved_mode,
                    saved_sorted,
                );
                let SingleBucketHit::One(cidx) = single_hit else {
                    return self.finish_axis(run, sess, AxisStep::More);
                };
                let it = self.state.direct_items.slots[sidx.0].items[cidx.0];
                let CandFound::Found(c) = it.into_cand(parent, spec.element) else {
                    return self.finish_axis(run, sess, AxisStep::More);
                };
                if local::cand_matches_kind(c, &spec.kinds) == Flag::Lowered {
                    return self.finish_axis(run, sess, AxisStep::More);
                }
                let MatchKeyProbe::Present(wanted) =
                    self.eval_key(run.step.source, ob, property)?
                else {
                    return self.finish_axis(run, sess, AxisStep::More);
                };
                self.state.key_stack.push(ActiveKeyFilter {
                    depth: self.state.cont_depth,
                    sibling,
                    property,
                    wanted,
                });
                sess.key_pushed = Flag::Raised;
                let step_res = self.step_cand(run, &mut sess, c)?;
                return self.finish_axis(run, sess, step_res);
            }
        }
        let cands: Vec<CachedDirectItem<T::Node>> = match wanted_hash {
            HashedKey::Wild => {
                let sl = match &owned {
                    OwnedItems::Taken(v) => v.as_slice(),
                    OwnedItems::Borrowed => self.state.direct_items.slots[sidx.0].items.as_slice(),
                };
                (0..sl.len())
                    .filter(|&i| dir(Count(i), sl))
                    .map(|i| sl[i])
                    .collect()
            }
            HashedKey::Hash(hv) => {
                let sl = match &owned {
                    OwnedItems::Taken(v) => v.as_slice(),
                    OwnedItems::Borrowed => self.state.direct_items.slots[sidx.0].items.as_slice(),
                };
                let mut idxs: Vec<Count> = match self.state.sibling_index.slots[kslot]
                    .buckets
                    .get(&hv)
                {
                    None => Vec::new(),
                    Some(SiblingBucket::One(c)) => {
                        if dir(*c, sl) {
                            vec![*c]
                        } else {
                            Vec::new()
                        }
                    }
                    Some(SiblingBucket::Many(l)) => {
                        l.iter().copied().filter(|&c| dir(c, sl)).collect()
                    }
                };
                for &w in &self.state.sibling_index.slots[kslot].wildcards {
                    if dir(w, sl) {
                        idxs.push(w);
                    }
                }
                restore_items(
                    &mut self.state.direct_items.slots[sidx.0],
                    &mut owned,
                    parent,
                    saved_mode,
                    saved_sorted,
                );
                if idxs.is_empty() {
                    return self.finish_axis(run, sess, AxisStep::More);
                }
                if !self.state.sibling_index.slots[kslot].wildcards.is_empty() {
                    idxs.sort_unstable();
                    idxs.dedup();
                }
                let sl = &self.state.direct_items.slots[sidx.0].items;
                idxs.into_iter().map(|c| sl[c.0]).collect()
            }
        };
        restore_items(
            &mut self.state.direct_items.slots[sidx.0],
            &mut owned,
            parent,
            saved_mode,
            saved_sorted,
        );
        let MatchKeyProbe::Present(wanted) = self.eval_key(run.step.source, ob, property)? else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        self.state.key_stack.push(ActiveKeyFilter {
            depth: self.state.cont_depth,
            sibling,
            property,
            wanted,
        });
        sess.key_pushed = Flag::Raised;
        let mut step_res = AxisStep::More;
        let iter_cands: Vec<CachedDirectItem<T::Node>> = if reverse_last {
            cands.into_iter().rev().collect()
        } else {
            cands
        };
        for it in iter_cands {
            if let CandFound::Found(c) = it.into_cand(parent, spec.element)
                && local::cand_matches_kind(c, &spec.kinds) == Flag::Raised
            {
                step_res = self.step_cand(run, &mut sess, c)?;
                if step_res != AxisStep::More || (reverse_last && sess.has_hit() == Flag::Raised) {
                    break;
                }
            }
        }
        self.finish_axis(run, sess, step_res)
    }
}
