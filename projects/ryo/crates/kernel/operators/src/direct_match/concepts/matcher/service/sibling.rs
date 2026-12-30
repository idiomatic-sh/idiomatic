//! Sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{AxisStep, MatchFlow, PrefixCandidate, PrefixLookup, RootNode};
use super::super::types::{
    AxisEval, CachedDirectItem, Cand, CandFound, PrefixIndex, PrefixScan, VmRun,
};
use super::{
    DirectItemFetch, DirectItemLookup, MatcherSessionService, OwnerItemPos, ParentLookup,
    SiblingTarget, anc_counts, local, sib_cache,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode, SourceBytes};
use crate::direct_match::concepts::vm_ops::schema::{
    DirectItemsGranularity, OrderedProbe, SibAxisData, SiblingRange,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxFactBytesView;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};

impl PrefixIndex<'_> {
    /// Visit a candidate only when unseen or when it established a record.
    fn advance<Node>(
        &mut self,
        items: &[CachedDirectItem<Node>],
        spec: &SibAxisData,
        limit: Count,
        cursor: &mut Count,
    ) -> Result<PrefixLookup<PrefixCandidate<Node>>, WalkError>
    where
        Node: Copy,
    {
        while cursor.0 < limit.0 {
            let item = items.get(cursor.0).ok_or(WalkError::Library)?;
            cursor.0 += 1;
            let CachedDirectItem::Node { node, facts, .. } = item else {
                continue;
            };
            if local::kind_filter_matches(&spec.kinds, facts.kind) == Flag::Lowered {
                continue;
            }
            let Ok(pos) = self
                .by_kind
                .binary_search_by_key(&facts.kind, |scan| scan.kind)
            else {
                return Err(WalkError::Library);
            };
            let scan = self.by_kind.get_mut(pos).ok_or(WalkError::Library)?;
            if scan.seen < *cursor
                || scan
                    .records(self.history)?
                    .binary_search_by_key(cursor, |rec| rec.end)
                    .is_ok()
            {
                return Ok(PrefixLookup::Found(PrefixCandidate {
                    pos: Count(pos),
                    node: *node,
                }));
            }
        }
        Ok(PrefixLookup::Absent)
    }

    /// The completed prefix also covers gaps and absent facts.
    fn complete(&mut self, spec: &SibAxisData, end: Count) {
        for scan in self.by_kind.iter_mut() {
            if local::kind_filter_matches(&spec.kinds, scan.kind) == Flag::Raised {
                scan.seen = scan.seen.max(end);
            }
        }
    }

    /// Expose only the kinds present on the active parent.
    fn lanes(&self) -> impl Iterator<Item = &PrefixScan> {
        self.by_kind.iter()
    }

    /// The minimum frontier is the last prefix observed for all eligible kinds.
    fn frontier(&self, spec: &SibAxisData, limit: Count) -> Count {
        self.lanes()
            .filter(|scan| local::kind_filter_matches(&spec.kinds, scan.kind) == Flag::Raised)
            .fold(limit, |end, scan| end.min(scan.seen))
    }

    /// Read a right operand only after a left fact exists.
    fn has_witness(&self, spec: &SibAxisData, end: Count) -> Result<Flag, WalkError> {
        for scan in self.lanes() {
            if local::kind_filter_matches(&spec.kinds, scan.kind) == Flag::Raised
                && scan
                    .records(self.history)?
                    .first()
                    .is_some_and(|rec| rec.end <= end)
            {
                return Ok(Flag::Raised);
            }
        }
        Ok(Flag::Lowered)
    }
}

/// Resolve the parent AST node owning a keyed-child list (`owner` itself).
const fn resolve_child_nav_parent<Node>(owner: Cand<Node>) -> ParentLookup<Node>
where
    Node: Copy,
{
    match owner {
        Cand::Node { node, facts, .. } => ParentLookup::Found(AncestorFrame {
            node,
            kind: facts.kind,
        }),
        Cand::Token { .. } => ParentLookup::Absent,
    }
}

/// Resolve the enclosing parent AST node owning the sibling list containing `owner`.
fn resolve_sibling_owner_parent<Node>(
    run: &VmRun<'_, '_, Node>,
    owner: Cand<Node>,
) -> ParentLookup<Node>
where
    Node: Copy,
{
    match owner {
        Cand::Token {
            owner: token_owner, ..
        } => ParentLookup::Found(token_owner),
        Cand::Node { .. } => match run
            .step
            .extra_ancestors
            .last()
            .or_else(|| run.step.base_ancestors.last())
            .copied()
        {
            Some(parent) => ParentLookup::Found(parent),
            None => ParentLookup::Absent,
        },
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Locate `owner` inside the cached direct-items slot `sidx`.
    pub(super) fn find_owner_item_pos(&self, sidx: Count, owner: Cand<T::Node>) -> OwnerItemPos {
        let Some(slot) = self.state.direct_items.slots.get(sidx.0) else {
            return OwnerItemPos::Absent;
        };
        let items = &slot.active.items;
        let matches_owner = |item: CachedDirectItem<T::Node>| match (item, owner) {
            (CachedDirectItem::Node { node: lhs, .. }, Cand::Node { node: rhs, .. }) => lhs == rhs,
            (
                CachedDirectItem::Token {
                    token: lhs,
                    idx: lhs_idx,
                    ..
                },
                Cand::Token {
                    token: rhs,
                    pos: rhs_pos,
                    ..
                },
            ) => {
                lhs.span == rhs.span
                    && lhs.kind == rhs.kind
                    && (lhs.span.start < lhs.span.end || lhs_idx == rhs_pos)
            }
            (
                CachedDirectItem::Node { .. } | CachedDirectItem::Token { .. },
                Cand::Node { .. } | Cand::Token { .. },
            ) => false,
        };
        let found = if slot.active.sorted_by_start == Flag::Raised {
            let start = owner.span().start;
            let lo = items.partition_point(|item| item.start_offset() < start);
            items.get(lo..).and_then(|tail| {
                tail.iter()
                    .take_while(|item| item.start_offset() == start)
                    .position(|&item| matches_owner(item))
                    .map(|off| lo + off)
            })
        } else {
            items.iter().position(|&item| matches_owner(item))
        };
        match found {
            Some(pos) => OwnerItemPos::Found {
                pos: Count(pos),
                len: Count(items.len()),
            },
            None => OwnerItemPos::Absent,
        }
    }

    /// Evaluate `prev`/`next` sibling navigation over `line_tokens` for `MatchElement::Line`.
    fn exec_line_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        nav: Navigation,
    ) -> Result<MatchFlow, WalkError> {
        let target = match (owner, nav) {
            (
                Cand::Token {
                    owner: parent, pos, ..
                },
                Navigation::Prev,
            ) => pos.0.checked_sub(1).and_then(|idx| {
                axis.run
                    .step
                    .line_tokens
                    .get(idx)
                    .copied()
                    .map(|tok| Cand::Token {
                        owner: parent,
                        token: tok,
                        fi: Count(idx),
                        pos: Count(idx),
                    })
            }),
            (
                Cand::Token {
                    owner: parent, pos, ..
                },
                Navigation::Next,
            ) => {
                let idx = pos.0 + 1;
                axis.run
                    .step
                    .line_tokens
                    .get(idx)
                    .copied()
                    .map(|tok| Cand::Token {
                        owner: parent,
                        token: tok,
                        fi: Count(idx),
                        pos: Count(idx),
                    })
            }
            (
                Cand::Node { .. } | Cand::Token { .. },
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Parent
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Leading
                | Navigation::Next
                | Navigation::Declaration
                | Navigation::Shadowed,
            ) => None,
        };
        let step_res = if let Some(cand) = target {
            self.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        self.finish_axis(axis, step_res)
    }

    /// Evaluate single-step sibling navigation. A significant token retains
    /// its dense rank until an operation asks for the full ordinal.
    fn exec_adjacent_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let one = self
            .state
            .direct_items
            .slots
            .get(target.sidx.0)
            .and_then(|slot| match spec.nav {
                Navigation::Prev => {
                    let idx = target.pos.0.checked_sub(1)?;
                    slot.active.items.get(idx).copied()
                }
                Navigation::Next => slot.active.items.get(target.pos.0 + 1).copied(),
                Navigation::Prior => {
                    let prefix = slot.active.items.get(..target.pos.0)?;
                    prefix
                        .get(
                            sib_cache::direct_item_significant_end(prefix)
                                .0
                                .checked_sub(1)?,
                        )
                        .copied()
                }
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Parent
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Leading
                | Navigation::Declaration
                | Navigation::Shadowed => None,
            });
        let res = if let Some(item) = one
            && let CandFound::Found(mut cand) = item.into_cand(target.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            if target.actual_granularity == DirectItemsGranularity::SignificantTokens
                && let Cand::Token { fi, .. } = &mut cand
            {
                *fi = UNRESOLVED_FI;
            }
            self.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        self.finish_axis(axis, res)
    }

    /// Evaluate reverse-order `CollectLast` scan for `after`/`before` siblings.
    fn exec_collect_last_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, mut cursor) = match spec.nav {
            Navigation::After => (0_usize, target.pos.0),
            Navigation::Before => (target.pos.0 + 1, target.len.0),
            Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::Parent
            | Navigation::Ancestor
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Leading
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => (0_usize, 0_usize),
        };
        let mut cur_sidx = target.sidx;
        let mut step_res = AxisStep::More;
        while cursor > lo {
            cursor -= 1;
            let DirectItemFetch { lookup, valid_sidx } = self.fetch_direct_item(
                axis.run.step,
                target.parent.node,
                target.actual_granularity,
                cur_sidx,
                Count(cursor),
            );
            cur_sidx = valid_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = self.step_cand(axis, cand)?;
                if step_res != AxisStep::More || axis.sess.has_hit() == Flag::Raised {
                    break;
                }
            }
        }
        self.finish_axis(axis, step_res)
    }

    /// Probe the known prefix, then visit only unseen siblings until the first match.
    fn exec_prior_extreme(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
        probe: OrderedProbe,
    ) -> Result<MatchFlow, WalkError> {
        let RootNode::Bound(other) = self.state.join_node(probe.other) else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let tree = self.tree;
        let slot = self
            .state
            .direct_items
            .slots
            .get_mut(target.sidx.0)
            .ok_or(WalkError::Library)?;
        let items = &slot.active.items;
        let limit = target.pos;
        let mut index = self.state.prefixes.projection(
            Count(axis.run.step.base_ancestors.len()),
            target.parent.node,
            probe.improves,
            items,
        )?;
        let next = |lanes: &mut PrefixIndex<'_>, cursor: &mut Count| {
            while let PrefixLookup::Found(PrefixCandidate { pos, node }) =
                lanes.advance(items, spec, limit, cursor)?
            {
                let scan = lanes.by_kind.get_mut(pos.0).ok_or(WalkError::Library)?;
                if scan.seen >= *cursor {
                    return Ok(PrefixLookup::Found(pos));
                }
                let fact = tree.fact_bytes(node, SyntaxProperty::StaticName)?;
                let improved = match SyntaxFactBytesView::from(&fact) {
                    SyntaxFactBytesView::Bytes(slice) => scan.extend(
                        lanes.history,
                        *cursor,
                        SourceBytes(slice.into()),
                        probe.improves,
                    )?,
                    SyntaxFactBytesView::Absent => Flag::Lowered,
                };
                scan.seen = *cursor;
                if improved == Flag::Raised {
                    return Ok(PrefixLookup::Found(pos));
                }
            }
            Ok::<_, WalkError>(PrefixLookup::Absent)
        };
        let matches_prior = |source: &PrefixIndex<'_>,
                             scan: &PrefixScan,
                             end: Count,
                             right: &PrefixLookup<SourceBytes<'_>>| {
            if let PrefixLookup::Found(value) = right
                && let PrefixLookup::Found(order) =
                    scan.compare(source.history, end, SourceBytes(value.0))?
            {
                return Ok(local::apply_ord(probe.operator, order));
            }
            Ok::<_, WalkError>(Flag::Lowered)
        };
        let mut end = index.frontier(spec, limit);
        let hit = if index.has_witness(spec, end)? == Flag::Lowered
            && matches!(next(&mut index, &mut end)?, PrefixLookup::Absent)
        {
            Flag::Lowered
        } else {
            let mut compare = |right: PrefixLookup<SourceBytes<'_>>| -> Result<Flag, WalkError> {
                for scan in index.lanes() {
                    if local::kind_filter_matches(&spec.kinds, scan.kind) == Flag::Raised
                        && matches_prior(&index, scan, end, &right)? == Flag::Raised
                    {
                        return Ok(Flag::Raised);
                    }
                }
                while let PrefixLookup::Found(idx) = next(&mut index, &mut end)? {
                    let scan = index.by_kind.get(idx.0).ok_or(WalkError::Library)?;
                    if matches_prior(&index, scan, end, &right)? == Flag::Raised {
                        return Ok(Flag::Raised);
                    }
                }
                Ok(Flag::Lowered)
            };
            let other_fact = tree.fact_bytes(other, SyntaxProperty::StaticName)?;
            match SyntaxFactBytesView::from(&other_fact) {
                SyntaxFactBytesView::Bytes(slice) => {
                    compare(PrefixLookup::Found(SourceBytes(slice.into())))?
                }
                SyntaxFactBytesView::Absent => compare(PrefixLookup::Absent)?,
            }
        };
        index.complete(spec, end);
        let step = if hit == Flag::Raised {
            axis.sess.record_probe_hit()
        } else {
            AxisStep::More
        };
        self.finish_axis(axis, step)
    }

    /// Evaluate range sibling scan (`after`, `before`, `leading`) directly over cached items (zero copy).
    fn exec_range_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, hi) = match spec.nav {
            Navigation::After => (0_usize, target.pos.0),
            Navigation::Before => (target.pos.0 + 1, target.len.0),
            Navigation::Leading => {
                let prefix = self
                    .state
                    .direct_items
                    .slots
                    .get(target.sidx.0)
                    .and_then(|slot| slot.active.items.get(..target.pos.0))
                    .ok_or(WalkError::Library)?;
                let start = sib_cache::direct_item_significant_end(prefix).0;
                (start, target.pos.0)
            }
            Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::Parent
            | Navigation::Ancestor
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => (0_usize, 0_usize),
        };
        let mut cur_sidx = target.sidx;
        let mut step_res = AxisStep::More;
        for cursor in lo..hi {
            let DirectItemFetch { lookup, valid_sidx } = self.fetch_direct_item(
                axis.run.step,
                target.parent.node,
                target.actual_granularity,
                cur_sidx,
                Count(cursor),
            );
            cur_sidx = valid_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = self.step_cand(axis, cand)?;
                if step_res != AxisStep::More {
                    break;
                }
            }
        }
        self.finish_axis(axis, step_res)
    }

    /// Execute a keyed child/field axis while tracking `parent` as an ancestor when requested.
    fn exec_keyed_child_nav(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        parent: AncestorFrame<T::Node>,
        sidx: Count,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        if spec.anc == AncScope::Track {
            axis.run.step.extra_ancestors.push(parent);
            anc_counts::anc_counts_add_kind(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                parent.kind,
            )?;
        }
        let res = self.eval_keyed(axis, parent, sidx, Count(0), spec);
        if spec.anc == AncScope::Track {
            let popped = axis.run.step.extra_ancestors.pop();
            debug_assert!(popped.is_some(), "tracked ancestor frame must be popped");
            let sub_res = anc_counts::anc_counts_sub_kind(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                parent.kind,
            );
            let flow = res?;
            sub_res?;
            return Ok(flow);
        }
        res
    }

    /// Execute a sibling or keyed-child axis step.
    pub(super) fn exec_sibling_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        if spec.element == MatchElement::Line {
            return self.exec_line_sibling(axis, owner, spec.nav);
        }
        let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
        let ParentLookup::Found(parent) = (if is_child_nav {
            resolve_child_nav_parent(owner)
        } else {
            resolve_sibling_owner_parent(axis.run, owner)
        }) else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let actual_granularity = match owner {
            Cand::Node { .. } if spec.nav == Navigation::Prior => {
                DirectItemsGranularity::SignificantTokens
            }
            Cand::Node { .. }
                if is_child_nav
                    || (spec.element == MatchElement::Node
                        && matches!(spec.nav, Navigation::After | Navigation::Before)) =>
            {
                DirectItemsGranularity::NodesOnly
            }
            Cand::Token { .. } | Cand::Node { .. } => DirectItemsGranularity::AllTokens,
        };
        let sidx = self.ensure_direct_items_exact(axis.run.step, parent.node, actual_granularity);
        if is_child_nav {
            return self.exec_keyed_child_nav(axis, parent, sidx, spec);
        }
        let (pos, len) = if let Cand::Token {
            fi: UNRESOLVED_FI,
            pos: rank,
            ..
        } = owner
        {
            let location = self.token_location(axis.run, parent.node, rank)?;
            let slot = self
                .state
                .direct_items
                .slots
                .get(sidx.0)
                .ok_or(WalkError::Library)?;
            (location.position, Count(slot.active.items.len()))
        } else {
            let OwnerItemPos::Found { pos, len } = self.find_owner_item_pos(sidx, owner) else {
                return self.finish_axis(axis, AxisStep::More);
            };
            (pos, len)
        };
        if (spec.nav == Navigation::After && pos.0 == 0)
            || (spec.nav == Navigation::Before && pos.0 + 1 >= len.0)
        {
            return self.finish_axis(axis, AxisStep::More);
        }
        if matches!(spec.nav, Navigation::After | Navigation::Before)
            && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
        {
            return self.eval_keyed(axis, parent, sidx, pos, spec);
        }
        let target = SiblingTarget {
            parent,
            sidx,
            pos,
            len,
            actual_granularity,
        };
        if matches!(
            spec.nav,
            Navigation::Prev | Navigation::Next | Navigation::Prior
        ) {
            return self.exec_adjacent_sibling(axis, target, spec);
        }
        if axis.sess.exec() == AxisExec::CollectLast
            && matches!(spec.nav, Navigation::After | Navigation::Before)
        {
            return self.exec_collect_last_sibling(axis, target, spec);
        }
        match spec.range {
            SiblingRange::All => self.exec_range_sibling(axis, target, spec),
            SiblingRange::PriorExtreme(probe) => self.exec_prior_extreme(axis, target, spec, probe),
        }
    }
}
