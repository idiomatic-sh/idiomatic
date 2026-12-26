//! Profiled `TrieDispatchServicePort` implementation.

use super::interface::{
    TrieDispatchInput, TrieDispatchServicePort, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledNeedle, KindLut, RequiredNeedle, SplitKey, TRIE_EMPTY, TextTrie,
    TrieId, TrieNode,
};
use crate::direct_match::schema::{
    ClauseId, DedupGen, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDS_NEXT,
    FG_NEEDS_PREV, GateFlags, SourceBytes,
};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, OperatorTag, SiblingEdges,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, NameText, SyntaxProperty};

const MAX_TRIE_BYTE_SCAN: usize = 4096;
const MAX_INLINE_NEEDLE_SPAN: usize = 2048;

enum SiblingEdgesCache {
    Unchecked,
    Known(SiblingEdges),
}

#[inline]
const fn sib_allows(edges: SiblingEdges, gate_flags: GateFlags) -> Flag {
    if (gate_flags.0 & FG_NEEDS_PREV) != 0
        && matches!(edges, SiblingEdges::NoPrev | SiblingEdges::Neither)
    {
        return Flag::Lowered;
    }
    if (gate_flags.0 & FG_NEEDS_NEXT) != 0
        && matches!(edges, SiblingEdges::NoNext | SiblingEdges::Neither)
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

#[inline]
fn needle_is_in(needle: &CompiledNeedle, hay: SourceBytes<'_>) -> Flag {
    let matched = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(b) => memchr::memchr(*b, hay.0).is_some(),
        CompiledNeedle::NonAscii => !hay.0.is_ascii(),
        CompiledNeedle::Finder(_, f) => f.find(hay.0).is_some(),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(ps) in needles {
        if !ps.iter().any(|p| needle_is_in(p, hay) == Flag::Raised) {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

#[inline]
fn slice_span(src: SourceBytes<'_>, sp: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let lo = usize::try_from(sp.start.0).map_err(|_| WalkError::Library)?;
    let hi = usize::try_from(sp.end.0).map_err(|_| WalkError::Library)?;
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

#[inline]
const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[inline]
fn text_trie_get(trie: &TextTrie, key: SourceBytes<'_>) -> TrieId {
    match trie {
        TextTrie::Empty => TRIE_EMPTY,
        TextTrie::Small(entries) => {
            for (w, id) in entries {
                if w.as_ref() == key.0 {
                    return *id;
                }
            }
            TRIE_EMPTY
        }
        TextTrie::Hash {
            min_len,
            max_len,
            len_mask,
            first_byte,
            last_byte,
            map,
        } => {
            let len = key.0.len();
            if len < usize::from(*min_len) || len > usize::from(*max_len) {
                return TRIE_EMPTY;
            }
            if len < 64 && (len_mask & (1_u64 << len)) == 0 {
                return TRIE_EMPTY;
            }
            if let Some(&b) = key.0.first()
                && b < 128
                && (first_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
            {
                return TRIE_EMPTY;
            }
            if let Some(&b) = key.0.last()
                && b < 128
                && (last_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
            {
                return TRIE_EMPTY;
            }
            match map.get(key.0) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            }
        }
    }
}

#[inline]
fn kind_lut_get(lut: &KindLut, kind: KindBits) -> TrieId {
    let raw = u16::from(kind);
    match lut {
        KindLut::Empty => TRIE_EMPTY,
        KindLut::One(k0, id0) => {
            if *k0 == raw {
                *id0
            } else {
                TRIE_EMPTY
            }
        }
        KindLut::Two(k0, id0, k1, id1) => {
            if *k0 == raw {
                *id0
            } else if *k1 == raw {
                *id1
            } else {
                TRIE_EMPTY
            }
        }
        KindLut::Table {
            kind_to_slot,
            slots,
        } => {
            let Some(&slot) = kind_to_slot.get(usize::from(raw)) else {
                return TRIE_EMPTY;
            };
            if slot == u8::MAX {
                return TRIE_EMPTY;
            }
            match slots.get(usize::from(slot)) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            }
        }
    }
}

#[inline]
fn advance_gen(gen_counter: &mut DedupGen, dedup_gen: DedupGen) -> DedupGen {
    if dedup_gen.0 != 0 {
        return dedup_gen;
    }
    let next = gen_counter.0.wrapping_add(1);
    *gen_counter = if next == 0 { DedupGen(1) } else { DedupGen(next) };
    *gen_counter
}

struct TrieFrame<Node> {
    cur: Node,
    cur_facts: NodeFacts,
    id: TrieId,
    dedup_gen: DedupGen,
}

#[inline]
fn push_if_live<Node>(
    stack: &mut Vec<TrieFrame<Node>>,
    cur: Node,
    cur_facts: NodeFacts,
    id: TrieId,
    dedup_gen: DedupGen,
) {
    if trie_is_empty(id) == Flag::Lowered {
        stack.push(TrieFrame {
            cur,
            cur_facts,
            id,
            dedup_gen,
        });
    }
}

pub(super) struct TrieDispatchService<I> {
    instruments: I,
    node_gen: DedupGen,
    dispatched_gen: Vec<DedupGen>,
    gen_epoch: DedupGen,
}

impl<I: Instruments> TrieDispatchService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            node_gen: DedupGen(0),
            dispatched_gen: Vec::new(),
            gen_epoch: DedupGen(0),
        }
    }
}

impl<I: Instruments> TrieDispatchServicePort for TrieDispatchService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TrieDispatchReader<'a, Self, T>
    where
        Self: 'a;

    fn reset_file(&mut self, clause_count: Count) {
        self.node_gen = DedupGen(0);
        if self.dispatched_gen.len() < clause_count.0 {
            self.dispatched_gen.resize(clause_count.0, DedupGen(0));
        }
        self.dispatched_gen.fill(DedupGen(0));
        self.gen_epoch = DedupGen(0);
    }
}

/// Per-file trie dispatch reader borrowing the owning trie-dispatch service and one live syntax tree.
pub(super) struct TrieDispatchReader<'a, Owner, T: SyntaxTreeServicePort> {
    owner: &'a mut Owner,
    tree: &'a T,
    field_buf: Vec<T::Node>,
    stack: Vec<TrieFrame<T::Node>>,
}

impl<'a, Owner, T: SyntaxTreeServicePort> TrieDispatchReader<'a, Owner, T> {
    #[inline]
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self {
            owner,
            tree,
            field_buf: Vec::new(),
            stack: Vec::new(),
        }
    }

    #[inline]
    fn lookup_split(
        &self,
        input: &TrieDispatchInput<'_, T::Node>,
        key: &SplitKey,
        cur: T::Node,
        cur_facts: NodeFacts,
    ) -> Result<TrieId, WalkError> {
        Ok(match key {
            SplitKey::Tag(lut) => match cur_facts.tag {
                OperatorTag::Kind(tk) => kind_lut_get(lut, tk),
                OperatorTag::Absent => TRIE_EMPTY,
            },
            SplitKey::Text(branches) => {
                let bytes = if cur_facts.span == input.root_facts.span {
                    input.nbytes
                } else {
                    slice_span(input.source, cur_facts.span)?
                };
                text_trie_get(branches, bytes)
            }
            SplitKey::StaticName(branches) => {
                match self.tree.fact(cur, SyntaxProperty::StaticName)? {
                    SyntaxValue::Text(name) => {
                        text_trie_get(branches, SourceBytes(name.as_bytes()))
                    }
                    _ => TRIE_EMPTY,
                }
            }
            SplitKey::QualifiedName(branches) => {
                match self.tree.fact(cur, SyntaxProperty::QualifiedName)? {
                    SyntaxValue::Text(name) => {
                        text_trie_get(branches, SourceBytes(name.as_bytes()))
                    }
                    _ => TRIE_EMPTY,
                }
            }
            SplitKey::BindingState(branches) => {
                match self.tree.fact(cur, SyntaxProperty::BindingState)? {
                    SyntaxValue::BindingState(state) => {
                        text_trie_get(branches, SourceBytes(NameText::from(state).0.as_bytes()))
                    }
                    _ => TRIE_EMPTY,
                }
            }
            SplitKey::BindingAccess(branches) => {
                match self.tree.fact(cur, SyntaxProperty::BindingAccess)? {
                    SyntaxValue::BindingAccess(access) => {
                        text_trie_get(branches, SourceBytes(NameText::from(access).0.as_bytes()))
                    }
                    _ => TRIE_EMPTY,
                }
            }
            SplitKey::BindingKind(branches) => {
                match self.tree.fact(cur, SyntaxProperty::BindingKind)? {
                    SyntaxValue::Text(kind) => {
                        text_trie_get(branches, SourceBytes(kind.as_bytes()))
                    }
                    _ => TRIE_EMPTY,
                }
            }
            SplitKey::Op(branches) => match self.tree.operator(cur) {
                NodeOperator::Present { span, .. } => {
                    text_trie_get(branches, slice_span(input.source, span)?)
                }
                NodeOperator::Absent => TRIE_EMPTY,
            },
            SplitKey::ParentKind(lut) => input
                .ancestors
                .last()
                .map_or(TRIE_EMPTY, |par| kind_lut_get(lut, par.facts.kind)),
            SplitKey::FirstByte {
                lut,
                buckets,
                non_ascii,
            } => {
                let first_b = if cur_facts.span == input.root_facts.span {
                    input.nbytes.0.first().copied()
                } else {
                    slice_span(input.source, cur_facts.span)?.0.first().copied()
                };
                match first_b {
                    Some(b) if b < 128 => {
                        let idx = lut[usize::from(b)];
                        if idx != u8::MAX {
                            match buckets.get(usize::from(idx)) {
                                Some(&id) => id,
                                None => TRIE_EMPTY,
                            }
                        } else {
                            TRIE_EMPTY
                        }
                    }
                    Some(_) => *non_ascii,
                    None => TRIE_EMPTY,
                }
            }
            SplitKey::HasByte { byte, next } => {
                let bytes = if cur_facts.span == input.root_facts.span {
                    input.nbytes
                } else {
                    slice_span(input.source, cur_facts.span)?
                };
                if bytes.0.len() > MAX_TRIE_BYTE_SCAN || memchr::memchr(*byte, bytes.0).is_some() {
                    *next
                } else {
                    TRIE_EMPTY
                }
            }
        })
    }
}

impl<'a, Owner, T: SyntaxTreeServicePort> From<(&'a mut Owner, &'a T)>
    for TrieDispatchReader<'a, Owner, T>
{
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

#[inline]
fn admit_leaf_gate<Node>(
    dispatched_gen: &mut [DedupGen],
    gen_epoch: &mut DedupGen,
    edges: SiblingEdges,
    input: &TrieDispatchInput<'_, Node>,
    cid: ClauseId,
    gate: ClauseFastGate,
    dedup_gen: DedupGen,
) -> Flag {
    if dedup_gen.0 != 0 {
        if dedup_gen.0 < gen_epoch.0 {
            dispatched_gen.fill(DedupGen(0));
        }
        *gen_epoch = dedup_gen;
        let slot = &mut dispatched_gen[cid.0];
        if *slot == dedup_gen {
            return Flag::Lowered;
        }
        *slot = dedup_gen;
    }
    if gate.flags == 0 && gate.min_len == 0 && gate.needle_a == 0 {
        return Flag::Raised;
    }
    let nlen = input.nbytes.0.len();
    if nlen < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & (FG_NEEDS_PREV | FG_NEEDS_NEXT)) != 0
        && sib_allows(edges, GateFlags(gate.flags)) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 && nlen <= MAX_INLINE_NEEDLE_SPAN {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, input.nbytes.0).is_some()
        } else {
            memchr::memchr(gate.needle_a, input.nbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && input.root_facts.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    let c = &input.program.clauses[cid.0];
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&b) = input.nbytes.0.first()
        && b < 128
        && (c.first_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0
        && nlen <= MAX_INLINE_NEEDLE_SPAN
        && needles_ok(&c.root_needles, input.nbytes) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

impl<Owner, T: SyntaxTreeServicePort> TrieDispatchReader<'_, Owner, T> {
    #[inline]
    fn resolve_sib_edges(
        &self,
        root: T::Node,
        cache: &mut SiblingEdgesCache,
        gate: ClauseFastGate,
    ) -> SiblingEdges {
        if (gate.flags & (FG_NEEDS_PREV | FG_NEEDS_NEXT)) == 0 {
            return SiblingEdges::Both;
        }
        match *cache {
            SiblingEdgesCache::Known(e) => e,
            SiblingEdgesCache::Unchecked => {
                let e = self.tree.sibling_edges(root);
                *cache = SiblingEdgesCache::Known(e);
                e
            }
        }
    }
}

impl<I: Instruments, T: SyntaxTreeServicePort> TrieDispatchSessionServicePort<T::Node>
    for TrieDispatchReader<'_, TrieDispatchService<I>, T>
{
    #[inline]
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TrieDispatchInput<'_, T::Node>,
        out: &mut Vec<ClauseId>,
    ) -> Result<(), WalkError> {
        let instruments = self.owner.instruments.clone();
        instruments.measure_leaf(PointName::from(module_path!()), || {
            out.clear();
            self.stack.clear();
            let mut cur = input.root;
            let mut cur_facts = input.root_facts;
            let mut cur_id = input.trie_id;
            let mut dedup_gen = DedupGen(0);
            let mut sib_edges = SiblingEdgesCache::Unchecked;
            loop {
                if trie_is_empty(cur_id) == Flag::Raised
                    || active.trie_live[cur_id.0 as usize] == Flag::Lowered
                {
                    let Some(frame) = self.stack.pop() else {
                        break Ok(());
                    };
                    cur = frame.cur;
                    cur_facts = frame.cur_facts;
                    cur_id = frame.id;
                    dedup_gen = frame.dedup_gen;
                    continue;
                }
                match &input.program.trie_arena[cur_id.0 as usize] {
                    TrieNode::SingleLeaf { cid, gate, .. } => {
                        let clause_id = ClauseId(usize::from(*cid));
                        let edges = self.resolve_sib_edges(input.root, &mut sib_edges, *gate);
                        if admit_leaf_gate(
                            &mut self.owner.dispatched_gen,
                            &mut self.owner.gen_epoch,
                            edges,
                            &input,
                            clause_id,
                            *gate,
                            dedup_gen,
                        ) == Flag::Raised
                        {
                            out.push(clause_id);
                        }
                        cur_id = TRIE_EMPTY;
                    }
                    TrieNode::Leaf(leaf) => {
                        let words = std::iter::once((leaf.word0, leaf.mask0))
                            .chain(leaf.extra.iter().copied());
                        for (word_idx, mask) in words {
                            let Some(&admitted) = active.admitted_bits.get(usize::from(word_idx)) else {
                                continue;
                            };
                            let mut live = mask & admitted.0;
                            while live != 0 {
                                let bit = live.trailing_zeros() as usize;
                                live &= live - 1;
                                let clause_id = ClauseId((usize::from(word_idx) << 6) | bit);
                                let gate = input.program.fast_gates[clause_id.0];
                                let edges = self.resolve_sib_edges(
                                    input.root,
                                    &mut sib_edges,
                                    gate,
                                );
                                if admit_leaf_gate(
                                    &mut self.owner.dispatched_gen,
                                    &mut self.owner.gen_epoch,
                                    edges,
                                    &input,
                                    clause_id,
                                    gate,
                                    dedup_gen,
                                ) == Flag::Raised
                                {
                                    out.push(clause_id);
                                }
                            }
                        }
                        cur_id = TRIE_EMPTY;
                    }
                    TrieNode::ResetToRoot { next, .. } => {
                        cur = input.root;
                        cur_facts = input.root_facts;
                        cur_id = *next;
                    }
                    TrieNode::Split { key, fallback, .. } => {
                        let fb = *fallback;
                        let sub = match self.lookup_split(&input, key, cur, cur_facts) {
                            Ok(v) => v,
                            Err(e) => break Err(e),
                        };
                        if trie_is_empty(sub) == Flag::Lowered {
                            push_if_live(&mut self.stack, cur, cur_facts, fb, dedup_gen);
                            cur_id = sub;
                        } else {
                            cur_id = fb;
                        }
                    }
                    TrieNode::Field {
                        field,
                        by_kind,
                        any_kind,
                        absent,
                        fallback,
                        ..
                    } => {
                        push_if_live(&mut self.stack, cur, cur_facts, *fallback, dedup_gen);
                        match self.tree.field_child(cur, *field) {
                            FieldChild::Absent => cur_id = *absent,
                            FieldChild::Single(ch) => {
                                let cf = self.tree.node(ch);
                                let sub = kind_lut_get(by_kind, cf.kind);
                                cur = ch;
                                cur_facts = cf;
                                if trie_is_empty(sub) == Flag::Lowered {
                                    push_if_live(&mut self.stack, ch, cf, *any_kind, dedup_gen);
                                    cur_id = sub;
                                } else {
                                    cur_id = *any_kind;
                                }
                            }
                            FieldChild::Multiple => {
                                let base = self.field_buf.len();
                                self.tree.field_children(cur, *field, &mut self.field_buf);
                                let end = self.field_buf.len();
                                if base == end {
                                    self.field_buf.truncate(base);
                                    cur_id = *absent;
                                } else {
                                    let cur_gen = advance_gen(&mut self.owner.node_gen, dedup_gen);
                                    for i in (base..end).rev() {
                                        let ch = self.field_buf[i];
                                        let cf = self.tree.node(ch);
                                        push_if_live(&mut self.stack, ch, cf, *any_kind, cur_gen);
                                        let sub = kind_lut_get(by_kind, cf.kind);
                                        push_if_live(&mut self.stack, ch, cf, sub, cur_gen);
                                    }
                                    self.field_buf.truncate(base);
                                    cur_id = TRIE_EMPTY;
                                }
                            }
                        }
                    }
                    TrieNode::ChildKind {
                        by_kind, fallback, ..
                    } => {
                        push_if_live(&mut self.stack, cur, cur_facts, *fallback, dedup_gen);
                        let base = self.field_buf.len();
                        self.tree.children(cur, &mut self.field_buf);
                        let end = self.field_buf.len();
                        if base < end {
                            let cur_gen = advance_gen(&mut self.owner.node_gen, dedup_gen);
                            for i in (base..end).rev() {
                                let ch = self.field_buf[i];
                                let cf = self.tree.node(ch);
                                let sub = kind_lut_get(by_kind, cf.kind);
                                push_if_live(&mut self.stack, cur, cur_facts, sub, cur_gen);
                            }
                        }
                        self.field_buf.truncate(base);
                        cur_id = TRIE_EMPTY;
                    }
                }
            }
        })
    }
}
