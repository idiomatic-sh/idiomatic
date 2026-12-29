//! Sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::super::constants::UNRESOLVED_FI;
use super::super::types::{
    AxisEval, AxisStep, CachedDirectItem, Cand, CandFound, MatchFlow, PrefixCandidate, PrefixIndex,
    PrefixScan, RootNode, VmRun,
};
use super::session::SessionStage;
pub(super) use super::sibling_items::DirectItemLookup;
use super::{MatcherCore, cache, local};
use crate::direct_match::concepts::vm_ir::ops::{
    DirectItemsGranularity, OrderedProbe, SibAxisData, SiblingRange,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use crate::direct_match::schema::SourceBytes;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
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
    ) -> Result<FactBytesMatch<PrefixCandidate<Node>>, WalkError>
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
                return Ok(FactBytesMatch::Found(PrefixCandidate {
                    pos: Count(pos),
                    node: *node,
                }));
            }
        }
        Ok(FactBytesMatch::Absent)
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

/// Outcome of locating the enclosing parent frame for a sibling or child-keyed axis.
#[derive(Clone, Copy)]
enum ParentLookup<Node> {
    /// No parent frame exists (e.g., root node or token owner on child nav).
    Absent,
    /// Enclosing parent AST node frame.
    Found(AncestorFrame<Node>),
}

/// Outcome of locating `owner` inside its parent's cached direct-items list.
#[derive(Clone, Copy)]
pub(super) enum OwnerItemPos {
    /// Owner item was not found in the parent's direct-items slice.
    Absent,
    /// Zero-based position and total list length.
    Found {
        /// Zero-based index of `owner`.
        pos: usize,
        /// Total length of the parent's direct-items list.
        len: usize,
    },
}

/// Bundled sibling slice location for unkeyed sibling scan helpers.
#[derive(Clone, Copy)]
struct SiblingTarget<Node> {
    /// Enclosing parent AST node frame.
    parent: AncestorFrame<Node>,
    /// Slot index in `DirectItemsCache`.
    sidx: Count,
    /// Zero-based position of `owner` inside the cached items slice.
    pos: usize,
    /// Total length of the cached items slice.
    len: usize,
    /// Exact cached direct-items granularity for index-preserving cache re-validation.
    actual_granularity: DirectItemsGranularity,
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

/// Locate `owner` inside the cached direct-items slot `sidx`.
pub(super) fn find_owner_item_pos<T>(
    session_svc: &MatcherCore<'_, T>,
    sidx: Count,
    owner: Cand<T::Node>,
) -> OwnerItemPos
where
    T: SyntaxTreeServicePort,
{
    let Some(slot) = session_svc.state.direct_items.slots.get(sidx.0) else {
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
            pos,
            len: items.len(),
        },
        None => OwnerItemPos::Absent,
    }
}

/// Borrowed execution stage for `sibling.rs`.
pub(super) struct SiblingStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<T> SiblingStage<'_, MatcherCore<'_, T>>
where
    T: SyntaxTreeServicePort,
{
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
            SessionStage { svc: self.svc }.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        SessionStage { svc: self.svc }.finish_axis(axis, step_res)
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
            .svc
            .state
            .direct_items
            .slots
            .get(target.sidx.0)
            .and_then(|slot| match spec.nav {
                Navigation::Prev => {
                    let idx = target.pos.checked_sub(1)?;
                    slot.active.items.get(idx).copied()
                }
                Navigation::Next => slot.active.items.get(target.pos + 1).copied(),
                Navigation::Prior => {
                    let prefix = slot.active.items.get(..target.pos)?;
                    prefix
                        .get(CachedDirectItem::significant_end(prefix).0.checked_sub(1)?)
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
            SessionStage { svc: self.svc }.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        SessionStage { svc: self.svc }.finish_axis(axis, res)
    }

    /// Evaluate reverse-order `CollectLast` scan for `after`/`before` siblings.
    fn exec_collect_last_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, mut cursor) = match spec.nav {
            Navigation::After => (0_usize, target.pos),
            Navigation::Before => (target.pos + 1, target.len),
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
            let (lookup, next_sidx) = super::sibling_items::SiblingItemsStage { svc: self.svc }
                .fetch_direct_item(
                    axis.run.step,
                    target.parent.node,
                    target.actual_granularity,
                    cur_sidx,
                    cursor,
                );
            cur_sidx = next_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = SessionStage { svc: self.svc }.step_cand(axis, cand)?;
                if step_res != AxisStep::More || axis.sess.has_hit() == Flag::Raised {
                    break;
                }
            }
        }
        SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }

    /// Probe the known prefix, then visit only unseen siblings until the first match.
    fn exec_prior_extreme(
        self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
        probe: OrderedProbe,
    ) -> Result<MatchFlow, WalkError> {
        let RootNode::Bound(other) = self.svc.state.join_node(probe.other) else {
            return SessionStage { svc: self.svc }.finish_axis(axis, AxisStep::More);
        };
        let tree = self.svc.tree;
        let slot = self
            .svc
            .state
            .direct_items
            .slots
            .get_mut(target.sidx.0)
            .ok_or(WalkError::Library)?;
        let items = &slot.active.items;
        let limit = Count(target.pos);
        let mut index = self.svc.state.prefixes.projection(
            Count(axis.run.step.base_ancestors.len()),
            target.parent.node,
            probe.improves,
            items,
        )?;
        let next = |lanes: &mut PrefixIndex<'_>, cursor: &mut Count| {
            while let FactBytesMatch::Found(PrefixCandidate { pos, node }) =
                lanes.advance(items, spec, limit, cursor)?
            {
                let scan = lanes.by_kind.get_mut(pos.0).ok_or(WalkError::Library)?;
                if scan.seen >= *cursor {
                    return Ok(FactBytesMatch::Found(pos));
                }
                let change = tree.with_fact_bytes(node, SyntaxProperty::StaticName, |bytes| {
                    scan.extend(lanes.history, *cursor, SourceBytes(bytes), probe.improves)
                })?;
                scan.seen = *cursor;
                if let FactBytesMatch::Found(improved) = change
                    && improved? == Flag::Raised
                {
                    return Ok(FactBytesMatch::Found(pos));
                }
            }
            Ok::<_, WalkError>(FactBytesMatch::Absent)
        };
        let matches_prior = |source: &PrefixIndex<'_>,
                             scan: &PrefixScan,
                             end: Count,
                             right: &FactBytesMatch<SourceBytes<'_>>| {
            if let FactBytesMatch::Found(value) = right
                && let FactBytesMatch::Found(order) =
                    scan.compare(source.history, end, SourceBytes(value.0))?
            {
                return Ok(local::apply_ord(probe.operator, order));
            }
            Ok::<_, WalkError>(Flag::Lowered)
        };
        let mut end = index.frontier(spec, limit);
        let hit = if index.has_witness(spec, end)? == Flag::Lowered
            && matches!(next(&mut index, &mut end)?, FactBytesMatch::Absent)
        {
            Flag::Lowered
        } else {
            let mut compare = |right: FactBytesMatch<SourceBytes<'_>>| -> Result<Flag, WalkError> {
                for scan in index.lanes() {
                    if local::kind_filter_matches(&spec.kinds, scan.kind) == Flag::Raised
                        && matches_prior(&index, scan, end, &right)? == Flag::Raised
                    {
                        return Ok(Flag::Raised);
                    }
                }
                while let FactBytesMatch::Found(idx) = next(&mut index, &mut end)? {
                    let scan = index.by_kind.get(idx.0).ok_or(WalkError::Library)?;
                    if matches_prior(&index, scan, end, &right)? == Flag::Raised {
                        return Ok(Flag::Raised);
                    }
                }
                Ok(Flag::Lowered)
            };
            match tree.with_fact_bytes(other, SyntaxProperty::StaticName, |value| {
                compare(FactBytesMatch::Found(SourceBytes(value)))
            })? {
                FactBytesMatch::Found(res) => res?,
                FactBytesMatch::Absent => compare(FactBytesMatch::Absent)?,
            }
        };
        index.complete(spec, end);
        let step = if hit == Flag::Raised {
            axis.sess.record_probe_hit()
        } else {
            AxisStep::More
        };
        SessionStage { svc: self.svc }.finish_axis(axis, step)
    }

    /// Evaluate range sibling scan (`after`, `before`, `leading`) directly over cached items (zero copy).
    fn exec_range_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, hi) = match spec.nav {
            Navigation::After => (0_usize, target.pos),
            Navigation::Before => (target.pos + 1, target.len),
            Navigation::Leading => {
                let prefix = self
                    .svc
                    .state
                    .direct_items
                    .slots
                    .get(target.sidx.0)
                    .and_then(|slot| slot.active.items.get(..target.pos))
                    .ok_or(WalkError::Library)?;
                let start = CachedDirectItem::significant_end(prefix).0;
                (start, target.pos)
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
            let (lookup, next_sidx) = super::sibling_items::SiblingItemsStage { svc: self.svc }
                .fetch_direct_item(
                    axis.run.step,
                    target.parent.node,
                    target.actual_granularity,
                    cur_sidx,
                    cursor,
                );
            cur_sidx = next_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = SessionStage { svc: self.svc }.step_cand(axis, cand)?;
                if step_res != AxisStep::More {
                    break;
                }
            }
        }
        SessionStage { svc: self.svc }.finish_axis(axis, step_res)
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
            cache::anc_counts_add_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                parent.kind,
            )?;
        }
        let res = super::keyed::KeyedStage { svc: self.svc }.eval_keyed(
            axis,
            parent,
            sidx,
            Count(0),
            spec,
        );
        if spec.anc == AncScope::Track {
            let popped = axis.run.step.extra_ancestors.pop();
            debug_assert!(popped.is_some(), "tracked ancestor frame must be popped");
            let sub_res = cache::anc_counts_sub_kind(
                &mut self.svc.state.anc_query_counts,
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
        mut self,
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
            return SessionStage { svc: self.svc }.finish_axis(axis, AxisStep::More);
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
        let sidx = super::sibling_items::SiblingItemsStage { svc: self.svc }
            .ensure_direct_items_exact(axis.run.step, parent.node, actual_granularity);
        if is_child_nav {
            return self.exec_keyed_child_nav(axis, parent, sidx, spec);
        }
        let (pos, len) = if let Cand::Token {
            fi: UNRESOLVED_FI,
            pos: rank,
            ..
        } = owner
        {
            let location = super::sibling_items::SiblingItemsStage { svc: self.svc }
                .token_location(axis.run, parent.node, rank)?;
            let slot = self
                .svc
                .state
                .direct_items
                .slots
                .get(sidx.0)
                .ok_or(WalkError::Library)?;
            (location.position.0, slot.active.items.len())
        } else {
            let OwnerItemPos::Found { pos, len } = find_owner_item_pos(self.svc, sidx, owner)
            else {
                return SessionStage { svc: self.svc }.finish_axis(axis, AxisStep::More);
            };
            (pos, len)
        };
        if (spec.nav == Navigation::After && pos == 0)
            || (spec.nav == Navigation::Before && pos + 1 >= len)
        {
            return SessionStage { svc: self.svc }.finish_axis(axis, AxisStep::More);
        }
        if matches!(spec.nav, Navigation::After | Navigation::Before)
            && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
        {
            return super::keyed::KeyedStage { svc: self.svc }.eval_keyed(
                axis,
                parent,
                sidx,
                Count(pos),
                spec,
            );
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
