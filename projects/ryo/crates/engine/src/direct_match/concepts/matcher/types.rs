//! Passive data types and reusable per-file scratch buffers for the flat register VM matcher.

use crate::direct_match::schema::{BoundSlot, EdgeId, MAX_VM_REGS, MatcherBreakdown};
use crate::direct_walk::schema::AncestorFrame;
use compact_str::CompactString;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

/// Whether the matcher session should cache direct tokens on the currently visited root node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RootTokenCache {
    /// Cache `TokenSelection::All` on the visited root node across multiple clauses.
    Cache,
    /// Query tokens directly without caching on the visited root node.
    #[default]
    Direct,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum ExactKeyLiteral {
    Integer(Box<str>),
    Double(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum EdgeKeyOwned {
    Bytes(Box<[u8]>),
    Number(i64),
    Text(CompactString),
    Expr {
        shape: Box<str>,
        literals: Box<[ExactKeyLiteral]>,
    },
    Wild,
}

#[derive(Clone, Copy)]
pub(super) enum CachedDirectItem<Node> {
    Node {
        node: Node,
        facts: NodeFacts,
        idx: Count,
    },
    Token {
        token: SyntaxToken,
        idx: Count,
    },
}

impl<Node: Copy> CachedDirectItem<Node> {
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

    pub(super) const fn into_cand(
        self,
        parent: AncestorFrame<Node>,
        element: MatchElement,
    ) -> Option<Cand<Node>> {
        match self {
            Self::Node { node, facts, idx } if !matches!(element, MatchElement::Token) => {
                Some(Cand::Node {
                    node,
                    facts,
                    fi: idx,
                })
            }
            Self::Token { token, idx } if !matches!(element, MatchElement::Node) => {
                Some(Cand::Token {
                    owner: parent,
                    token,
                    fi: idx,
                    pos: idx,
                })
            }
            _ => None,
        }
    }
}

pub(super) struct DirectItemsSlot<Node> {
    pub(super) start: Offset,
    pub(super) end: Offset,
    pub(super) with_tokens: Flag,
    pub(super) valid: Flag,
    pub(super) items: Vec<CachedDirectItem<Node>>,
}

impl<Node> Default for DirectItemsSlot<Node> {
    fn default() -> Self {
        Self {
            start: Offset(0),
            end: Offset(0),
            with_tokens: Flag::Lowered,
            valid: Flag::Lowered,
            items: Vec::new(),
        }
    }
}

pub(super) struct DirectItemsCache<Node> {
    pub(super) slots: [DirectItemsSlot<Node>; 2],
}

impl<Node> Default for DirectItemsCache<Node> {
    fn default() -> Self {
        Self {
            slots: [DirectItemsSlot::default(), DirectItemsSlot::default()],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SiblingIndexTag {
    pub(super) start: Offset,
    pub(super) end: Offset,
    pub(super) edge: EdgeId,
}

pub(super) enum SiblingBucket {
    One(Count),
    Many(Vec<Count>),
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

#[derive(Default)]
pub(super) struct SiblingKeyIndex {
    pub(super) tag: SiblingIndexTag,
    pub(super) buckets: FxHashMap<u64, SiblingBucket>,
    pub(super) wildcards: Vec<Count>,
}

#[derive(Clone, Copy)]
pub(super) enum Cand<Node> {
    Node {
        node: Node,
        facts: NodeFacts,
        fi: Count,
    },
    Token {
        owner: AncestorFrame<Node>,
        token: SyntaxToken,
        fi: Count,
        pos: Count,
    },
}

impl<Node: Copy> Cand<Node> {
    pub(super) const fn span(self) -> ByteSpan {
        match self {
            Self::Node { facts, .. } => facts.span,
            Self::Token { token, .. } => token.span,
        }
    }
}

pub(super) struct ActiveKeyFilter {
    pub(super) depth: usize,
    pub(super) sibling: Count,
    pub(super) property: ryo_plan::pattern_plan::types::MatchProperty,
    pub(super) wanted: EdgeKeyOwned,
}

#[derive(Clone, Copy)]
pub(super) enum AncDelta {
    Unchanged,
    Pushed {
        saved_extra_len: usize,
    },
    Truncated {
        saved_base_len: usize,
        ne: usize,
        tail_start: usize,
        tail_len: usize,
    },
}

#[derive(Clone, Copy)]
pub(super) enum EndFrame {
    Emit,
    Probe {
        hit: bool,
    },
    Stream {
        cont_pc: usize,
        anc_delta: AncDelta,
        cand_hit: bool,
    },
    Collect {
        base_slot_len: usize,
        cand_hit: bool,
    },
    CollectKeys {
        base_slot_len: usize,
        sibling: Count,
        property: ryo_plan::pattern_plan::types::MatchProperty,
        idx: Count,
    },
}

pub(super) struct MatcherState<Node> {
    pub(super) root_node: Option<Node>,
    pub(super) root_tokens: Vec<SyntaxToken>,
    pub(super) root_tokens_valid: Flag,
    pub(super) cache_root_tokens: RootTokenCache,
    pub(super) sibling_index: SiblingKeyIndex,
    pub(super) nodes_buf: Vec<Node>,
    pub(super) toks_buf: Vec<SyntaxToken>,
    pub(super) sib_scratch: Vec<CachedDirectItem<Node>>,
    pub(super) direct_items: DirectItemsCache<Node>,
    pub(super) regs: Vec<Cand<Node>>,
    pub(super) slots: Vec<BoundSlot<Node>>,
    pub(super) conts: [EndFrame; MAX_VM_REGS],
    pub(super) cont_end_pc: [u16; MAX_VM_REGS],
    pub(super) cont_depth: usize,
    pub(super) snap_slots: Vec<BoundSlot<Node>>,
    pub(super) snap_ends: Vec<usize>,
    pub(super) key_stack: Vec<ActiveKeyFilter>,
    pub(super) anc_save: Vec<AncestorFrame<Node>>,
}

impl<Node> Default for MatcherState<Node> {
    fn default() -> Self {
        Self {
            root_node: None,
            root_tokens: Vec::new(),
            root_tokens_valid: Flag::Lowered,
            cache_root_tokens: RootTokenCache::Direct,
            sibling_index: SiblingKeyIndex::default(),
            nodes_buf: Vec::with_capacity(32),
            toks_buf: Vec::with_capacity(32),
            sib_scratch: Vec::with_capacity(16),
            direct_items: DirectItemsCache::default(),
            regs: Vec::with_capacity(MAX_VM_REGS),
            slots: Vec::with_capacity(MAX_VM_REGS),
            conts: [EndFrame::Emit; MAX_VM_REGS],
            cont_end_pc: [u16::MAX; MAX_VM_REGS],
            cont_depth: 0,
            snap_slots: Vec::new(),
            snap_ends: Vec::new(),
            key_stack: Vec::new(),
            anc_save: Vec::new(),
        }
    }
}

impl<Node: Copy> MatcherState<Node> {
    #[inline]
    pub(super) fn set_reg(&mut self, idx: usize, cand: Cand<Node>) {
        if idx < self.regs.len() {
            self.regs[idx] = cand;
        } else {
            self.regs.push(cand);
        }
    }

    #[inline]
    pub(super) fn find_slot(&self, want: Count) -> Option<BoundSlot<Node>> {
        self.slots.iter().find(|s| s.slot == want).copied()
    }
}

/// Per-node borrowed traversal context slices (pure data, zero dependencies).
#[derive(Debug)]
pub struct NodeStep<'a, Node> {
    /// Original UTF-8 source bytes.
    pub source: &'a [u8],
    /// Lazily populated line-start offsets.
    pub line_starts: &'a mut Vec<Count>,
    /// Ancestors borrowed from `direct_walk`.
    pub base_ancestors: &'a [AncestorFrame<Node>],
    /// Extra ancestors pushed while descending.
    pub extra_ancestors: &'a mut Vec<AncestorFrame<Node>>,
    /// Optional per-concept matcher timing accumulator (zero overhead when `None`).
    pub timing: Option<&'a mut MatcherBreakdown>,
}
