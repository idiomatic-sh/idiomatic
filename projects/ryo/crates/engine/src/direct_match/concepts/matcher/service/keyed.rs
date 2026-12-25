//! O(1) keyed sibling hash index (`eval_keyed`) and key hashing/extraction.

use super::super::types::{
    ActiveKeyFilter, CachedDirectItem as DirectItem, EdgeKeyOwned, EndFrame, ExactKeyLiteral,
    SiblingBucket, SiblingIndexTag, SiblingKeyIndex,
};
use super::sibling::cand_matches_kind;
use super::{AxisSession, AxisStep, Flow, VmCtx, exec_ops, local};
use instrumentation::Instruments;
use crate::direct_match::schema::{AncScope, BoundSlot, DirectBoundNode, SibAxisData, SibKeyMode};
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHasher;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{LiteralKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Count, Flag};
use ryo_plan::pattern_plan::types::{MatchProperty, Navigation};
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HashedKey {
    Hash(u64),
    Wild,
}

pub(super) fn eval_key_hash<T: SyntaxTreeServicePort>(
    tree: &T,
    src: &[u8],
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
) -> Result<Option<HashedKey>, WalkError> {
    let mut h = FxHasher::default();
    match prop {
        MatchProperty::Text => {
            let b = local::slice_of(
                src,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?;
            0_u8.hash(&mut h);
            b.hash(&mut h);
            Ok(Some(HashedKey::Hash(h.finish())))
        }
        MatchProperty::Op => match slot.node {
            DirectBoundNode::Node(n) => match tree.operator(n) {
                NodeOperator::Present { span, .. } => {
                    let b = local::slice_of(src, span)?;
                    0_u8.hash(&mut h);
                    b.hash(&mut h);
                    Ok(Some(HashedKey::Hash(h.finish())))
                }
                _ => Ok(None),
            },
            _ => Ok(None),
        },
        MatchProperty::Start => {
            1_u8.hash(&mut h);
            i64::from(slot.start.0).hash(&mut h);
            Ok(Some(HashedKey::Hash(h.finish())))
        }
        MatchProperty::End => {
            1_u8.hash(&mut h);
            i64::from(slot.end.0).hash(&mut h);
            Ok(Some(HashedKey::Hash(h.finish())))
        }
        MatchProperty::FieldIndex => {
            1_u8.hash(&mut h);
            i64::try_from(slot.field_index.0)
                .map_err(|_e| WalkError::Library)?
                .hash(&mut h);
            Ok(Some(HashedKey::Hash(h.finish())))
        }
        MatchProperty::Fact(p) => match match slot.node {
            DirectBoundNode::Node(n) => tree.fact(n, p)?,
            DirectBoundNode::Token { owner, token } => tree.token_fact(owner, token, p)?,
            DirectBoundNode::Leaf => return Ok(None),
        } {
            SyntaxValue::Number(n) => {
                1_u8.hash(&mut h);
                i64::from(n).hash(&mut h);
                Ok(Some(HashedKey::Hash(h.finish())))
            }
            SyntaxValue::Text(s) => {
                2_u8.hash(&mut h);
                s.as_str().hash(&mut h);
                Ok(Some(HashedKey::Hash(h.finish())))
            }
            SyntaxValue::Expression(ek) => {
                3_u8.hash(&mut h);
                ek.shape.as_ref().hash(&mut h);
                ek.literals.len().hash(&mut h);
                for l in &ek.literals {
                    match l {
                        LiteralKey::Integer(d) if !d.is_empty() => {
                            0_u8.hash(&mut h);
                            d.as_ref().hash(&mut h);
                        }
                        LiteralKey::Double(bits) => {
                            1_u8.hash(&mut h);
                            bits.hash(&mut h);
                        }
                        _ => return Ok(Some(HashedKey::Wild)),
                    }
                }
                Ok(Some(HashedKey::Hash(h.finish())))
            }
            _ => Ok(None),
        },
        _ => Err(WalkError::Library),
    }
}

pub(super) fn eval_key<T: SyntaxTreeServicePort>(
    tree: &T,
    src: &[u8],
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
) -> Result<Option<EdgeKeyOwned>, WalkError> {
    match prop {
        MatchProperty::Text => Ok(Some(EdgeKeyOwned::Bytes(
            local::slice_of(
                src,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?
            .into(),
        ))),
        MatchProperty::Op => match slot.node {
            DirectBoundNode::Node(n) => match tree.operator(n) {
                NodeOperator::Present { span, .. } => {
                    Ok(Some(EdgeKeyOwned::Bytes(local::slice_of(src, span)?.into())))
                }
                _ => Ok(None),
            },
            _ => Ok(None),
        },
        MatchProperty::Start => Ok(Some(EdgeKeyOwned::Number(i64::from(slot.start.0)))),
        MatchProperty::End => Ok(Some(EdgeKeyOwned::Number(i64::from(slot.end.0)))),
        MatchProperty::FieldIndex => Ok(Some(EdgeKeyOwned::Number(
            i64::try_from(slot.field_index.0).map_err(|_e| WalkError::Library)?,
        ))),
        MatchProperty::Fact(p) => match match slot.node {
            DirectBoundNode::Node(n) => tree.fact(n, p)?,
            DirectBoundNode::Token { owner, token } => tree.token_fact(owner, token, p)?,
            DirectBoundNode::Leaf => return Ok(None),
        } {
            SyntaxValue::Number(n) => Ok(Some(EdgeKeyOwned::Number(i64::from(n)))),
            SyntaxValue::Text(s) => Ok(Some(EdgeKeyOwned::Text(s))),
            SyntaxValue::Expression(ek) => {
                let mut lits = Vec::with_capacity(ek.literals.len());
                for l in &ek.literals {
                    match l {
                        LiteralKey::Integer(d) if !d.is_empty() => {
                            lits.push(ExactKeyLiteral::Integer(d.clone()))
                        }
                        LiteralKey::Double(bits) => lits.push(ExactKeyLiteral::Double(*bits)),
                        _ => return Ok(Some(EdgeKeyOwned::Wild)),
                    }
                }
                Ok(Some(EdgeKeyOwned::Expr {
                    shape: ek.shape,
                    literals: lits.into_boxed_slice(),
                }))
            }
            _ => Ok(None),
        },
        _ => Err(WalkError::Library),
    }
}

pub(super) fn eval_keyed<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    parent: AncestorFrame<T::Node>,
    sidx: usize,
    opos: usize,
    spec: &SibAxisData,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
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
        SibKeyMode::Unkeyed => return sess.finish(ctx, AxisStep::More),
    };
    let Some(ob) = ctx.state.find_slot(owner_slot) else {
        return Err(WalkError::Library);
    };
    let Some(wanted_hash) = eval_key_hash(ctx.tree, ctx.step.source, ob, property)? else {
        return sess.finish(ctx, AxisStep::More);
    };
    let n_items = ctx.state.direct_items.slots[sidx].items.len();
    if n_items <= 6 {
        let mut stack_items: [Option<DirectItem<T::Node>>; 6] = [None; 6];
        let mut count = 0_usize;
        let range = if spec.nav == Navigation::After {
            0..opos
        } else {
            (opos + 1)..n_items
        };
        for i in range {
            stack_items[count] = Some(ctx.state.direct_items.slots[sidx].items[i]);
            count += 1;
        }
        let mut key_pushed = false;
        let mut step_res = AxisStep::More;
        for slot_item in stack_items.iter().take(count) {
            let Some(it) = *slot_item else {
                continue;
            };
            let Some(c) = it.into_cand(parent, spec.element) else {
                continue;
            };
            if !cand_matches_kind(c, &spec.kinds) {
                continue;
            }
            if key_is_root {
                let sb = local::make_bound_slot(sibling, c);
                let Some(kh) = eval_key_hash(ctx.tree, ctx.step.source, sb, property)? else {
                    continue;
                };
                if wanted_hash != HashedKey::Wild && kh != HashedKey::Wild && kh != wanted_hash {
                    continue;
                }
            }
            if !key_pushed {
                let Some(wanted) = eval_key(ctx.tree, ctx.step.source, ob, property)? else {
                    return sess.finish(ctx, AxisStep::More);
                };
                ctx.state.key_stack.push(ActiveKeyFilter {
                    depth: ctx.state.cont_depth,
                    sibling,
                    property,
                    wanted,
                });
                sess.key_pushed = true;
                key_pushed = true;
            }
            step_res = sess.step_cand(ctx, c)?;
            if step_res != AxisStep::More {
                break;
            }
        }
        return sess.finish(ctx, step_res);
    }

    let tag = SiblingIndexTag {
        start: parent.facts.span.start,
        end: parent.facts.span.end,
        edge: spec.edge_id,
    };
    let mut owned: Option<Vec<DirectItem<T::Node>>> = None;
    let saved_with_tokens = ctx.state.direct_items.slots[sidx].with_tokens;
    if !cacheable || ctx.state.sibling_index.tag != tag {
        let items = std::mem::take(&mut ctx.state.direct_items.slots[sidx].items);
        ctx.state.direct_items.slots[sidx].valid = Flag::Lowered;
        ctx.state.sibling_index.tag = if cacheable {
            tag
        } else {
            SiblingIndexTag::default()
        };
        ctx.state.sibling_index.buckets.clear();
        ctx.state.sibling_index.wildcards.clear();
        let (skip_first, skip_last) = (
            spec.nav == Navigation::Before,
            spec.nav == Navigation::After,
        );
        let last_idx = items.len().saturating_sub(1);
        for (idx, &it) in items.iter().enumerate() {
            if (skip_first && idx == 0) || (skip_last && idx == last_idx) {
                continue;
            }
            let Some(c) = it.into_cand(parent, spec.element) else {
                continue;
            };
            if !cand_matches_kind(c, &spec.kinds) {
                continue;
            }
            if key_is_root {
                let sb = local::make_bound_slot(sibling, c);
                if let Some(kh) = eval_key_hash(ctx.tree, ctx.step.source, sb, property)? {
                    record_key_hash(&mut ctx.state.sibling_index, kh, Count(idx));
                }
            } else {
                let saved = ctx.state.slots.len();
                let depth = ctx.state.cont_depth;
                ctx.state.set_reg(sess.dst, c);
                ctx.state.conts[depth] = EndFrame::CollectKeys {
                    base_slot_len: saved,
                    sibling,
                    property,
                    idx: Count(idx),
                };
                ctx.state.cont_end_pc[depth] = sess.end_pc;
                ctx.state.cont_depth = depth + 1;
                let _ = exec_ops(ctx, sess.sub_pc)?;
                ctx.state.cont_depth = depth;
                ctx.state.slots.truncate(saved);
            }
        }
        owned = Some(items);
    }
    let dir = |i: usize| {
        if spec.nav == Navigation::After {
            i < opos
        } else {
            i > opos
        }
    };
    if let HashedKey::Hash(hv) = wanted_hash
        && ctx.state.sibling_index.wildcards.is_empty()
    {
        let single_hit = match ctx.state.sibling_index.buckets.get(&hv) {
            None => Some(None),
            Some(SiblingBucket::One(c)) => Some(dir(c.0).then_some(*c)),
            Some(SiblingBucket::Many(_)) => None,
        };
        if let Some(opt_idx) = single_hit {
            if let Some(items) = owned.take() {
                let sl = &mut ctx.state.direct_items.slots[sidx];
                sl.start = parent.facts.span.start;
                sl.end = parent.facts.span.end;
                sl.with_tokens = saved_with_tokens;
                sl.valid = Flag::Raised;
                sl.items = items;
            }
            let Some(cidx) = opt_idx else {
                return sess.finish(ctx, AxisStep::More);
            };
            let it = ctx.state.direct_items.slots[sidx].items[cidx.0];
            let Some(c) = it.into_cand(parent, spec.element) else {
                return sess.finish(ctx, AxisStep::More);
            };
            if !cand_matches_kind(c, &spec.kinds) {
                return sess.finish(ctx, AxisStep::More);
            }
            let Some(wanted) = eval_key(ctx.tree, ctx.step.source, ob, property)? else {
                return sess.finish(ctx, AxisStep::More);
            };
            ctx.state.key_stack.push(ActiveKeyFilter {
                depth: ctx.state.cont_depth,
                sibling,
                property,
                wanted,
            });
            sess.key_pushed = true;
            let step_res = sess.step_cand(ctx, c)?;
            return sess.finish(ctx, step_res);
        }
    }
    let cands: Vec<DirectItem<T::Node>> = match wanted_hash {
        HashedKey::Wild => {
            let sl = owned
                .as_deref()
                .unwrap_or(&ctx.state.direct_items.slots[sidx].items);
            (0..sl.len()).filter(|&i| dir(i)).map(|i| sl[i]).collect()
        }
        HashedKey::Hash(hv) => {
            let mut idxs: Vec<Count> = match ctx.state.sibling_index.buckets.get(&hv) {
                None => Vec::new(),
                Some(SiblingBucket::One(c)) => {
                    if dir(c.0) {
                        vec![*c]
                    } else {
                        Vec::new()
                    }
                }
                Some(SiblingBucket::Many(l)) => l.iter().copied().filter(|c| dir(c.0)).collect(),
            };
            for &w in &ctx.state.sibling_index.wildcards {
                if dir(w.0) {
                    idxs.push(w);
                }
            }
            if let Some(items) = owned.take() {
                let sl = &mut ctx.state.direct_items.slots[sidx];
                sl.start = parent.facts.span.start;
                sl.end = parent.facts.span.end;
                sl.with_tokens = saved_with_tokens;
                sl.valid = Flag::Raised;
                sl.items = items;
            }
            if idxs.is_empty() {
                return sess.finish(ctx, AxisStep::More);
            }
            if !ctx.state.sibling_index.wildcards.is_empty() {
                idxs.sort_unstable();
                idxs.dedup();
            }
            let sl = &ctx.state.direct_items.slots[sidx].items;
            idxs.into_iter().map(|c| sl[c.0]).collect()
        }
    };
    if let Some(items) = owned.take() {
        let sl = &mut ctx.state.direct_items.slots[sidx];
        sl.start = parent.facts.span.start;
        sl.end = parent.facts.span.end;
        sl.with_tokens = saved_with_tokens;
        sl.valid = Flag::Raised;
        sl.items = items;
    }
    let Some(wanted) = eval_key(ctx.tree, ctx.step.source, ob, property)? else {
        return sess.finish(ctx, AxisStep::More);
    };
    ctx.state.key_stack.push(ActiveKeyFilter {
        depth: ctx.state.cont_depth,
        sibling,
        property,
        wanted,
    });
    sess.key_pushed = true;
    let mut step_res = AxisStep::More;
    for it in cands {
        if let Some(c) = it.into_cand(parent, spec.element)
            && cand_matches_kind(c, &spec.kinds)
        {
            step_res = sess.step_cand(ctx, c)?;
            if step_res != AxisStep::More {
                break;
            }
        }
    }
    sess.finish(ctx, step_res)
}

pub(super) fn record_key_hash(index: &mut SiblingKeyIndex, kh: HashedKey, ci: Count) {
    match kh {
        HashedKey::Wild => {
            if index.wildcards.last() != Some(&ci) {
                index.wildcards.push(ci);
            }
        }
        HashedKey::Hash(hv) => {
            let _ = index
                .buckets
                .entry(hv)
                .and_modify(|entry| entry.push_dedup(ci))
                .or_insert(SiblingBucket::One(ci));
        }
    }
}
