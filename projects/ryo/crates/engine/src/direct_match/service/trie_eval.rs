//! Contiguous arena `DispatchTrie` evaluator (`eval_trie` and `SplitKey` lookup).

use super::visitor::{DirectMatchVisitor, NodeEvalCtx, span_bytes};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::schema::{ClauseSet, SplitKey, TrieId, TrieNode};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, OperatorTag,
};

impl<
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    I: Instruments,
    const PROFILED: bool,
> DirectMatchVisitor<'_, T, MS, I, PROFILED>
{
    #[inline]
    fn eval_leaf_word(
        &mut self,
        root: T::Node,
        root_facts: NodeFacts,
        ctx: &mut NodeEvalCtx<'_>,
        word_idx: u16,
        mask: u64,
        dedup_gen: u32,
    ) -> Result<(), WalkError> {
        let Some(&admitted) = self.scratch.admitted_bits.get(usize::from(word_idx)) else {
            return Ok(());
        };
        let mut live = mask & admitted;
        while live != 0 {
            let bit = live.trailing_zeros() as usize;
            live &= live - 1;
            let cid = (usize::from(word_idx) << 6) | bit;
            let gate = self.program.fast_gates[cid];
            self.try_dispatch(root, root_facts, ctx, cid, gate, dedup_gen)?;
        }
        Ok(())
    }

    #[inline]
    fn eval_leaf(
        &mut self,
        root: T::Node,
        root_facts: NodeFacts,
        ctx: &mut NodeEvalCtx<'_>,
        leaf: &ClauseSet,
        dedup_gen: u32,
    ) -> Result<(), WalkError> {
        if leaf.mask0 != 0 {
            self.eval_leaf_word(root, root_facts, ctx, leaf.word0, leaf.mask0, dedup_gen)?;
            for &(word_idx, mask) in &leaf.extra {
                self.eval_leaf_word(root, root_facts, ctx, word_idx, mask, dedup_gen)?;
            }
        }
        Ok(())
    }

    #[inline]
    fn lookup_split(
        &self,
        key: &SplitKey,
        root_facts: NodeFacts,
        cur: T::Node,
        cur_facts: NodeFacts,
        ctx: &NodeEvalCtx<'_>,
    ) -> Result<TrieId, WalkError> {
        Ok(match key {
            SplitKey::Tag(lut) => match cur_facts.tag {
                OperatorTag::Kind(tk) => lut.get(u16::from(tk)),
                OperatorTag::Absent => TrieId::EMPTY,
            },
            SplitKey::Text(branches) => {
                let bytes = if cur_facts.span == root_facts.span {
                    ctx.nbytes
                } else {
                    span_bytes(self.source, cur_facts.span)?
                };
                branches.get(bytes)
            }
            SplitKey::Op(branches) => match self.tree.operator(cur) {
                NodeOperator::Present { span, .. } => {
                    branches.get(span_bytes(self.source, span)?)
                }
                NodeOperator::Absent => TrieId::EMPTY,
            },
            SplitKey::ParentKind(lut) => self
                .ancestors
                .last()
                .map_or(TrieId::EMPTY, |par| lut.get(u16::from(par.facts.kind))),
            SplitKey::FirstByte {
                lut,
                buckets,
                non_ascii,
            } => {
                let first_b = if cur_facts.span == root_facts.span {
                    ctx.first_b
                } else {
                    span_bytes(self.source, cur_facts.span)?.first().copied()
                };
                match first_b {
                    Some(b) if b < 128 => {
                        let idx = lut[usize::from(b)];
                        if idx != u8::MAX {
                            buckets
                                .get(usize::from(idx))
                                .copied()
                                .unwrap_or(TrieId::EMPTY)
                        } else {
                            TrieId::EMPTY
                        }
                    }
                    Some(_) => *non_ascii,
                    None => TrieId::EMPTY,
                }
            }
        })
    }

    pub(super) fn eval_trie(
        &mut self,
        root: T::Node,
        root_facts: NodeFacts,
        mut cur: T::Node,
        mut cur_facts: NodeFacts,
        mut id: TrieId,
        ctx: &mut NodeEvalCtx<'_>,
        dedup_gen: u32,
    ) -> Result<(), WalkError> {
        while !id.is_empty() {
            match &self.program.trie_arena[id.0 as usize] {
                TrieNode::SingleLeaf {
                    cid,
                    word,
                    bit,
                    gate,
                } => {
                    if self
                        .scratch
                        .admitted_bits
                        .get(usize::from(*word))
                        .is_some_and(|&a| (a & *bit) != 0)
                    {
                        self.try_dispatch(
                            root,
                            root_facts,
                            ctx,
                            usize::from(*cid),
                            *gate,
                            dedup_gen,
                        )?;
                    }
                    return Ok(());
                }
                TrieNode::Leaf(leaf) => {
                    return self.eval_leaf(root, root_facts, ctx, leaf, dedup_gen);
                }
                TrieNode::ResetToRoot { live, next } => {
                    if !live.intersects(&self.scratch.admitted_bits) {
                        return Ok(());
                    }
                    cur = root;
                    cur_facts = root_facts;
                    id = *next;
                }
                TrieNode::Split {
                    live,
                    key,
                    fallback,
                } => {
                    if !live.intersects(&self.scratch.admitted_bits) {
                        return Ok(());
                    }
                    let fb = *fallback;
                    let sub = self.lookup_split(key, root_facts, cur, cur_facts, ctx)?;
                    if !sub.is_empty() {
                        if fb.is_empty() {
                            id = sub;
                            continue;
                        }
                        self.eval_trie(root, root_facts, cur, cur_facts, sub, ctx, dedup_gen)?;
                    }
                    id = fb;
                }
                TrieNode::Field {
                    live,
                    field,
                    by_kind,
                    any_kind,
                    absent,
                    fallback,
                } => {
                    if !live.intersects(&self.scratch.admitted_bits) {
                        return Ok(());
                    }
                    let (field, ak, abs, fb) = (*field, *any_kind, *absent, *fallback);
                    match self.tree.field_child(cur, field) {
                        FieldChild::Absent => {
                            if !abs.is_empty() {
                                if fb.is_empty() {
                                    id = abs;
                                    continue;
                                }
                                self.eval_trie(
                                    root, root_facts, cur, cur_facts, abs, ctx, dedup_gen,
                                )?;
                            }
                        }
                        FieldChild::Single(ch) => {
                            let cf = self.tree.node(ch);
                            let sub = by_kind.get(u16::from(cf.kind));
                            if !sub.is_empty() {
                                if ak.is_empty() && fb.is_empty() {
                                    cur = ch;
                                    cur_facts = cf;
                                    id = sub;
                                    continue;
                                }
                                self.eval_trie(root, root_facts, ch, cf, sub, ctx, dedup_gen)?;
                            }
                            if !ak.is_empty() {
                                if fb.is_empty() {
                                    cur = ch;
                                    cur_facts = cf;
                                    id = ak;
                                    continue;
                                }
                                self.eval_trie(root, root_facts, ch, cf, ak, ctx, dedup_gen)?;
                            }
                        }
                        FieldChild::Multiple => {
                            let base = self.field_buf.len();
                            self.tree.field_children(cur, field, &mut self.field_buf);
                            let end = self.field_buf.len();
                            if base == end {
                                if !abs.is_empty() {
                                    self.eval_trie(
                                        root, root_facts, cur, cur_facts, abs, ctx, dedup_gen,
                                    )?;
                                }
                            } else {
                                let cur_gen = if dedup_gen == 0 {
                                    self.next_gen()
                                } else {
                                    dedup_gen
                                };
                                for i in base..end {
                                    let ch = self.field_buf[i];
                                    let cf = self.tree.node(ch);
                                    let sub = by_kind.get(u16::from(cf.kind));
                                    if !sub.is_empty() {
                                        self.eval_trie(
                                            root, root_facts, ch, cf, sub, ctx, cur_gen,
                                        )?;
                                    }
                                    if !ak.is_empty() {
                                        self.eval_trie(
                                            root, root_facts, ch, cf, ak, ctx, cur_gen,
                                        )?;
                                    }
                                }
                            }
                            self.field_buf.truncate(base);
                        }
                    }
                    id = fb;
                }
                TrieNode::ChildKind {
                    live,
                    by_kind,
                    fallback,
                } => {
                    if !live.intersects(&self.scratch.admitted_bits) {
                        return Ok(());
                    }
                    let fb = *fallback;
                    let base = self.field_buf.len();
                    self.tree.children(cur, &mut self.field_buf);
                    let end = self.field_buf.len();
                    if base < end {
                        let cur_gen = if dedup_gen == 0 {
                            self.next_gen()
                        } else {
                            dedup_gen
                        };
                        for i in base..end {
                            let ch = self.field_buf[i];
                            let cf = self.tree.node(ch);
                            let sub = by_kind.get(u16::from(cf.kind));
                            if !sub.is_empty() {
                                self.eval_trie(
                                    root, root_facts, cur, cur_facts, sub, ctx, cur_gen,
                                )?;
                            }
                        }
                    }
                    self.field_buf.truncate(base);
                    id = fb;
                }
            }
        }
        Ok(())
    }
}
