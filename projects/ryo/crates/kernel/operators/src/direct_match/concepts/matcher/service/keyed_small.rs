//! Cached inline hash-array fast path for small (`<= 16`) root-keyed sibling lists.

use super::MatcherSessionService;
use super::local;
use super::super::constants::{SMALL_CACHED_LIMIT, SMALL_UNCACHED_LIMIT};
use super::super::interface::MatcherServicePort;
use super::super::types::{
    ActiveKeyFilter, AxisSession, AxisStep, CachedDirectItem, CachedKeyHash, CandFound, HashedKey,
    MatchFlow, MatchKeyProbe, SmallKeyedArgs, SmallSlot, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{KeyOrderGuard, SibAxisData};
use ryo_language::{Count, Flag};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::Navigation;

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    pub(super) fn eval_keyed_small_cached(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        spec: &SibAxisData,
        args: SmallKeyedArgs<T::Node>,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let sel = self.state.sibling_index.select(args.tag);
        let kslot = sel.idx.0;
        if sel.hit == Flag::Lowered {
            let idx_slot = &mut self.state.sibling_index.slots[kslot];
            idx_slot.tag = args.tag;
            idx_slot.buckets.clear();
            idx_slot.wildcards.clear();
            idx_slot.item_hashes.clear();
            idx_slot.item_hashes.reserve(args.n_items.0);
            for idx in 0..args.n_items.0 {
                let it = self.state.direct_items.slots[args.sidx.0].items[idx];
                let field_ok = match spec.nav {
                    Navigation::Field(req_field) => {
                        matches!(it, CachedDirectItem::Node { facts, .. } if facts.field == req_field)
                    }
                    _ => true,
                };
                let entry = if field_ok {
                    match it.into_cand(args.parent, spec.element) {
                        CandFound::Found(c)
                            if local::cand_matches_kind(c, &spec.kinds) == Flag::Raised =>
                        {
                            let sb = local::make_bound_slot(args.sibling, c);
                            match self.eval_key_hash(run.step.source, sb, args.property)? {
                                MatchKeyProbe::Present(HashedKey::Hash(h)) => {
                                    CachedKeyHash::Hash(h)
                                }
                                MatchKeyProbe::Present(HashedKey::Wild) => CachedKeyHash::Wild,
                                MatchKeyProbe::Absent => CachedKeyHash::Absent,
                            }
                        }
                        _ => CachedKeyHash::Absent,
                    }
                } else {
                    CachedKeyHash::Absent
                };
                self.state.sibling_index.slots[kslot]
                    .item_hashes
                    .push(entry);
            }
        }
        let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
        let wanted_hash = if !is_child_nav {
            match self.state.sibling_index.slots[kslot]
                .item_hashes
                .get(args.opos.0)
                .copied()
            {
                Some(CachedKeyHash::Hash(h)) => HashedKey::Hash(h),
                Some(CachedKeyHash::Wild) => HashedKey::Wild,
                _ => match self.eval_key_hash(run.step.source, args.ob, args.property)? {
                    MatchKeyProbe::Present(h) => h,
                    MatchKeyProbe::Absent => return self.finish_axis(run, sess, AxisStep::More),
                },
            }
        } else {
            match self.eval_key_hash(run.step.source, args.ob, args.property)? {
                MatchKeyProbe::Present(h) => h,
                MatchKeyProbe::Absent => return self.finish_axis(run, sess, AxisStep::More),
            }
        };
        let mut matched: [SmallSlot<T::Node>; SMALL_CACHED_LIMIT] =
            [SmallSlot::Empty; SMALL_CACHED_LIMIT];
        let mut count = 0_usize;
        let check_idx = |i: Count, hashes: &[CachedKeyHash]| match hashes[i.0] {
            CachedKeyHash::Absent => false,
            CachedKeyHash::Wild => true,
            CachedKeyHash::Hash(h) => match wanted_hash {
                HashedKey::Wild => true,
                HashedKey::Hash(wh) => h == wh,
            },
        };
        let hashes = &self.state.sibling_index.slots[kslot].item_hashes;
        let items = &self.state.direct_items.slots[args.sidx.0].items;
        if args.reverse_last == Flag::Raised {
            for i in (0..args.opos.0).rev() {
                if check_idx(Count(i), hashes) {
                    matched[count] = SmallSlot::Filled(items[i]);
                    count += 1;
                }
            }
        } else if is_child_nav {
            let need_after = spec.order_guard == KeyOrderGuard::AfterOwnerStart;
            for i in 0..args.n_items.0 {
                if (!need_after || items[i].start_offset() > args.ob.start)
                    && check_idx(Count(i), hashes)
                {
                    matched[count] = SmallSlot::Filled(items[i]);
                    count += 1;
                }
            }
        } else {
            let range = if spec.nav == Navigation::After {
                0..args.opos.0
            } else {
                (args.opos.0 + 1)..args.n_items.0
            };
            for i in range {
                if check_idx(Count(i), hashes) {
                    matched[count] = SmallSlot::Filled(items[i]);
                    count += 1;
                }
            }
        }
        if count == 0 {
            return self.finish_axis(run, sess, AxisStep::More);
        }
        let MatchKeyProbe::Present(wanted) =
            self.eval_key(run.step.source, args.ob, args.property)?
        else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        self.state.key_stack.push(ActiveKeyFilter {
            depth: self.state.cont_depth,
            sibling: args.sibling,
            property: args.property,
            wanted,
        });
        sess.key_pushed = Flag::Raised;
        let mut step_res = AxisStep::More;
        for slot_item in matched.iter().take(count) {
            let SmallSlot::Filled(it) = *slot_item else {
                continue;
            };
            let CandFound::Found(c) = it.into_cand(args.parent, spec.element) else {
                continue;
            };
            step_res = self.step_cand(run, &mut sess, c)?;
            if step_res != AxisStep::More
                || (args.reverse_last == Flag::Raised && sess.has_hit() == Flag::Raised)
            {
                break;
            }
        }
        self.finish_axis(run, sess, step_res)
    }

    pub(super) fn eval_keyed_small_uncached(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        spec: &SibAxisData,
        args: SmallKeyedArgs<T::Node>,
        wanted_hash: HashedKey,
        key_is_root: Flag,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let mut stack_items: [SmallSlot<T::Node>; SMALL_UNCACHED_LIMIT] =
            [SmallSlot::Empty; SMALL_UNCACHED_LIMIT];
        let mut count = 0_usize;
        if args.reverse_last == Flag::Raised {
            for i in (0..args.opos.0).rev() {
                stack_items[count] =
                    SmallSlot::Filled(self.state.direct_items.slots[args.sidx.0].items[i]);
                count += 1;
            }
        } else {
            let range = if spec.nav == Navigation::After {
                0..args.opos.0
            } else {
                (args.opos.0 + 1)..args.n_items.0
            };
            for i in range {
                stack_items[count] =
                    SmallSlot::Filled(self.state.direct_items.slots[args.sidx.0].items[i]);
                count += 1;
            }
        }
        let mut key_pushed = false;
        let mut step_res = AxisStep::More;
        for slot_item in stack_items.iter().take(count) {
            let SmallSlot::Filled(it) = *slot_item else {
                continue;
            };
            let CandFound::Found(c) = it.into_cand(args.parent, spec.element) else {
                continue;
            };
            if local::cand_matches_kind(c, &spec.kinds) == Flag::Lowered {
                continue;
            }
            if key_is_root == Flag::Raised {
                let sb = local::make_bound_slot(args.sibling, c);
                let MatchKeyProbe::Present(kh) =
                    self.eval_key_hash(run.step.source, sb, args.property)?
                else {
                    continue;
                };
                if wanted_hash != HashedKey::Wild && kh != HashedKey::Wild && kh != wanted_hash {
                    continue;
                }
            }
            if !key_pushed {
                let MatchKeyProbe::Present(wanted) =
                    self.eval_key(run.step.source, args.ob, args.property)?
                else {
                    return self.finish_axis(run, sess, AxisStep::More);
                };
                self.state.key_stack.push(ActiveKeyFilter {
                    depth: self.state.cont_depth,
                    sibling: args.sibling,
                    property: args.property,
                    wanted,
                });
                sess.key_pushed = Flag::Raised;
                key_pushed = true;
            }
            step_res = self.step_cand(run, &mut sess, c)?;
            if step_res != AxisStep::More
                || (args.reverse_last == Flag::Raised && sess.has_hit() == Flag::Raised)
            {
                break;
            }
        }
        self.finish_axis(run, sess, step_res)
    }
}
