//! Pure state, cache, and candidate helpers on `matcher::types` work data.

use super::super::constants::{BUF_INIT_CAP, SIB_SCRATCH_CAP, SIBLING_INDEX_SLOTS};
use super::super::types::{
    CachedDirectItem, Cand, CandFound, DirectItemsCache, DirectItemsMode, DirectItemsSlot,
    EndFrame, MatcherState, PcPos, RootNode, RootTokenCache, SiblingBucket, SiblingIndexTag,
    SiblingKeyCache, SiblingKeyIndex, SlotLookup, SlotSelect,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_match::schema::MAX_VM_REGS;
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::MatchElement;
use std::array;

pub(super) fn new_state<Node>() -> MatcherState<Node> {
    MatcherState {
        root_node: RootNode::Unset,
        root_tokens: Vec::new(),
        root_tokens_valid: Flag::Lowered,
        cache_root_tokens: RootTokenCache::Direct,
        sibling_index: SiblingKeyCache {
            slots: array::from_fn(|_| empty_sibling_index()),
            active: Count(0),
            next_evict: Count(0),
        },
        nodes_buf: Vec::with_capacity(BUF_INIT_CAP),
        toks_buf: Vec::with_capacity(BUF_INIT_CAP),
        sib_scratch: Vec::with_capacity(SIB_SCRATCH_CAP),
        direct_items: DirectItemsCache {
            slots: array::from_fn(|_| DirectItemsSlot {
                owner: RootNode::Unset,
                mode: DirectItemsMode::NodesOnly,
                sorted_by_start: Flag::Lowered,
                items: Vec::new(),
            }),
            next_evict: Count(0),
        },
        regs: Vec::with_capacity(MAX_VM_REGS),
        slots: Vec::with_capacity(MAX_VM_REGS),
        conts: [EndFrame::Emit; MAX_VM_REGS],
        cont_end_pc: [PcPos(u16::MAX); MAX_VM_REGS],
        cont_depth: Count(0),
        snap_slots: Vec::new(),
        snap_ends: Vec::new(),
        key_stack: Vec::new(),
        anc_save: Vec::new(),
        anc_pool: Vec::new(),
    }
}

pub(super) fn empty_sibling_tag<Node>() -> SiblingIndexTag<Node> {
    SiblingIndexTag {
        owner: RootNode::Unset,
        edge: EdgeId::default(),
        mode: DirectItemsMode::NodesOnly,
    }
}

fn empty_sibling_index<Node>() -> SiblingKeyIndex<Node> {
    SiblingKeyIndex {
        tag: empty_sibling_tag(),
        buckets: FxHashMap::default(),
        wildcards: Vec::new(),
        item_hashes: Vec::new(),
    }
}

impl<Node: Copy> Cand<Node> {
    #[inline]
    pub(super) const fn span(self) -> ByteSpan {
        match self {
            Self::Node { facts, .. } => facts.span,
            Self::Token { token, .. } => token.span,
        }
    }
}

impl<Node: Copy> MatcherState<Node> {
    #[inline]
    pub(super) fn set_reg(&mut self, idx: Count, cand: Cand<Node>) {
        if idx.0 < self.regs.len() {
            self.regs[idx.0] = cand;
        } else {
            self.regs.push(cand);
        }
    }

    #[inline]
    pub(super) fn find_slot(&self, want: Count) -> SlotLookup<Node> {
        match self.slots.iter().find(|s| s.slot == want).copied() {
            Some(bound) => SlotLookup::Found(bound),
            None => SlotLookup::Absent,
        }
    }
}

impl<Node: Copy> CachedDirectItem<Node> {
    #[inline]
    pub(super) const fn start_offset(&self) -> Offset {
        match *self {
            Self::Node { facts, .. } => facts.span.start,
            Self::Token { token, .. } => token.span.start,
        }
    }

    #[inline]
    pub(super) const fn end_offset(&self) -> Offset {
        match *self {
            Self::Node { facts, .. } => facts.span.end,
            Self::Token { token, .. } => token.span.end,
        }
    }

    #[inline]
    pub(super) const fn is_significant(&self) -> Flag {
        if matches!(
            self,
            Self::Node { .. }
                | Self::Token {
                    token: SyntaxToken {
                        significance: TokenSignificance::Significant,
                        ..
                    },
                    ..
                }
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    #[inline]
    pub(super) const fn into_cand(
        self,
        parent: AncestorFrame<Node>,
        element: MatchElement,
    ) -> CandFound<Node> {
        match self {
            Self::Node { node, facts, idx } if !matches!(element, MatchElement::Token) => {
                CandFound::Found(Cand::Node {
                    node,
                    facts,
                    fi: idx,
                })
            }
            Self::Token { token, idx } if !matches!(element, MatchElement::Node) => {
                CandFound::Found(Cand::Token {
                    owner: parent,
                    token,
                    fi: idx,
                    pos: idx,
                })
            }
            _ => CandFound::Absent,
        }
    }
}

impl DirectItemsMode {
    #[inline]
    pub(super) const fn satisfies(self, needed: Self) -> Flag {
        let ok = match (self, needed) {
            (Self::AllTokens, _) => true,
            (Self::SignificantTokens, Self::NodesOnly | Self::SignificantTokens) => true,
            (Self::NodesOnly, Self::NodesOnly) => true,
            _ => false,
        };
        if ok { Flag::Raised } else { Flag::Lowered }
    }
}

impl SiblingBucket {
    pub(super) fn push_dedup(&mut self, ci: Count) {
        match self {
            Self::One(first) => {
                if *first != ci {
                    let prev = *first;
                    *self = Self::Many(vec![prev, ci]);
                }
            }
            Self::Many(list) => {
                if list.last() != Some(&ci) {
                    list.push(ci);
                }
            }
        }
    }
}

impl<Node: PartialEq> SiblingKeyCache<Node> {
    #[inline]
    pub(super) fn select(&mut self, tag: SiblingIndexTag<Node>) -> SlotSelect {
        if let Some(i) = self.slots.iter().position(|s| s.tag == tag) {
            self.active = Count(i);
            return SlotSelect {
                idx: Count(i),
                hit: Flag::Raised,
            };
        }
        let idx = self.next_evict.0;
        self.next_evict = Count((idx + 1) % SIBLING_INDEX_SLOTS);
        self.active = Count(idx);
        SlotSelect {
            idx: Count(idx),
            hit: Flag::Lowered,
        }
    }
}
