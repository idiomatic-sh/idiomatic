//! Contiguous arena per-kind `DispatchTrie`, inline `SingleLeaf`, and `ClauseSet` bitmasks.

use rustc_hash::FxHashMap;
use ryo_language::FieldCode;

/// Dense 32-bit index into `DirectProgram::trie_arena` (`u32::MAX` = empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TrieId(pub(crate) u32);

impl TrieId {
    pub(crate) const EMPTY: Self = Self(u32::MAX);

    #[inline]
    pub(crate) const fn is_empty(self) -> bool {
        self.0 == u32::MAX
    }
}

impl Default for TrieId {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Packed `(word_idx, mask)` bitmask over contiguous-kind `ClauseId`s with inline 1-word fast-path.
#[derive(Clone, Debug)]
pub(crate) struct ClauseSet {
    pub(crate) word0: u16,
    pub(crate) mask0: u64,
    pub(crate) extra: Box<[(u16, u64)]>,
}

impl Default for ClauseSet {
    fn default() -> Self {
        Self {
            word0: 0,
            mask0: 0,
            extra: Box::new([]),
        }
    }
}

impl ClauseSet {
    pub(crate) fn from_ids(mut ids: Vec<u16>) -> Self {
        if ids.is_empty() {
            return Self::default();
        }
        ids.sort_unstable();
        ids.dedup();
        let mut words: Vec<(u16, u64)> = Vec::new();
        for id in ids {
            let w = id >> 6;
            let bit = 1_u64 << (id & 63);
            if let Some(last) = words.last_mut()
                && last.0 == w
            {
                last.1 |= bit;
            } else {
                words.push((w, bit));
            }
        }
        let (word0, mask0) = words[0];
        let extra = if words.len() > 1 {
            words[1..].to_vec().into_boxed_slice()
        } else {
            Box::new([])
        };
        Self {
            word0,
            mask0,
            extra,
        }
    }

    #[inline]
    pub(crate) fn intersects(&self, admitted: &[u64]) -> bool {
        if self.mask0 == 0 {
            return false;
        }
        if admitted
            .get(usize::from(self.word0))
            .is_some_and(|&a| (a & self.mask0) != 0)
        {
            return true;
        }
        if self.extra.is_empty() {
            return false;
        }
        self.extra.iter().any(|&(w, mask)| {
            admitted
                .get(usize::from(w))
                .is_some_and(|&a| (a & mask) != 0)
        })
    }

    #[inline]
    pub(crate) fn count_live(&self, admitted: &[u64]) -> u32 {
        if self.mask0 == 0 {
            return 0;
        }
        let mut total = admitted
            .get(usize::from(self.word0))
            .map_or(0, |&a| (a & self.mask0).count_ones());
        for &(w, mask) in &self.extra {
            if let Some(&a) = admitted.get(usize::from(w)) {
                total += (a & mask).count_ones();
            }
        }
        total
    }
}

/// Fast byte-slice to `TrieId` lookup with length, exact-length bitmask, and ASCII edge-byte pre-filters.
#[derive(Clone, Debug, Default)]
pub(crate) enum TextTrie {
    #[default]
    Empty,
    Small(Box<[(Box<[u8]>, TrieId)]>),
    Hash {
        min_len: u16,
        max_len: u16,
        len_mask: u64,
        first_byte: [u64; 2],
        last_byte: [u64; 2],
        map: FxHashMap<Box<[u8]>, TrieId>,
    },
}

impl TextTrie {
    pub(crate) fn from_map(raw: FxHashMap<Box<[u8]>, TrieId>) -> Self {
        if raw.is_empty() {
            return Self::Empty;
        }
        if raw.len() <= 3 {
            let mut entries: Vec<(Box<[u8]>, TrieId)> = raw.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            return Self::Small(entries.into_boxed_slice());
        }
        let mut min_len = usize::MAX;
        let mut max_len = 0_usize;
        let mut len_mask = 0_u64;
        let mut first_byte = [0_u64; 2];
        let mut last_byte = [0_u64; 2];
        let mut all_first_ascii = true;
        let mut all_last_ascii = true;
        for k in raw.keys() {
            let len = k.len();
            min_len = min_len.min(len);
            max_len = max_len.max(len);
            if len < 64 {
                len_mask |= 1_u64 << len;
            }
            match k.first().copied() {
                Some(b) if b < 128 => {
                    first_byte[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                }
                _ => all_first_ascii = false,
            }
            match k.last().copied() {
                Some(b) if b < 128 => {
                    last_byte[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                }
                _ => all_last_ascii = false,
            }
        }
        if !all_first_ascii {
            first_byte = [u64::MAX; 2];
        }
        if !all_last_ascii {
            last_byte = [u64::MAX; 2];
        }
        Self::Hash {
            min_len: u16::try_from(min_len).unwrap_or(0),
            max_len: u16::try_from(max_len).unwrap_or(u16::MAX),
            len_mask,
            first_byte,
            last_byte,
            map: raw,
        }
    }

    #[inline]
    pub(crate) fn get(&self, key: &[u8]) -> TrieId {
        match self {
            Self::Empty => TrieId::EMPTY,
            Self::Small(entries) => entries
                .iter()
                .find_map(|(w, id)| (w.as_ref() == key).then_some(*id))
                .unwrap_or(TrieId::EMPTY),
            Self::Hash {
                min_len,
                max_len,
                len_mask,
                first_byte,
                last_byte,
                map,
            } => {
                let len = key.len();
                if len < usize::from(*min_len) || len > usize::from(*max_len) {
                    return TrieId::EMPTY;
                }
                if len < 64 && (len_mask & (1_u64 << len)) == 0 {
                    return TrieId::EMPTY;
                }
                if let Some(&b) = key.first()
                    && b < 128
                    && (first_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
                {
                    return TrieId::EMPTY;
                }
                if let Some(&b) = key.last()
                    && b < 128
                    && (last_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
                {
                    return TrieId::EMPTY;
                }
                map.get(key).copied().unwrap_or(TrieId::EMPTY)
            }
        }
    }
}

/// Compact `u16 -> TrieId` dispatch table (inline 0/1/2 entries, dense LUT for `>= 3`).
#[derive(Clone, Debug, Default)]
pub(crate) enum KindLut {
    #[default]
    Empty,
    One(u16, TrieId),
    Two(u16, TrieId, u16, TrieId),
    Table {
        kind_to_slot: Box<[u8]>,
        slots: Box<[TrieId]>,
    },
}

impl KindLut {
    pub(crate) fn from_pairs(pairs: Vec<(u16, TrieId)>) -> Self {
        match pairs.as_slice() {
            [] => Self::Empty,
            &[(k0, id0)] => Self::One(k0, id0),
            &[(k0, id0), (k1, id1)] => Self::Two(k0, id0, k1, id1),
            _ => {
                let table_len = pairs
                    .iter()
                    .map(|&(k, _)| usize::from(k) + 1)
                    .max()
                    .unwrap_or(0);
                let mut kind_to_slot = vec![u8::MAX; table_len];
                let mut slots = Vec::with_capacity(pairs.len());
                for (k, id) in pairs {
                    if let Ok(slot) = u8::try_from(slots.len())
                        && slot < u8::MAX
                    {
                        kind_to_slot[usize::from(k)] = slot;
                        slots.push(id);
                    }
                }
                Self::Table {
                    kind_to_slot: kind_to_slot.into_boxed_slice(),
                    slots: slots.into_boxed_slice(),
                }
            }
        }
    }

    #[inline]
    pub(crate) const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    #[inline]
    pub(crate) fn get(&self, kind: u16) -> TrieId {
        match self {
            Self::Empty => TrieId::EMPTY,
            Self::One(k0, id0) => {
                if *k0 == kind {
                    *id0
                } else {
                    TrieId::EMPTY
                }
            }
            Self::Two(k0, id0, k1, id1) => {
                if *k0 == kind {
                    *id0
                } else if *k1 == kind {
                    *id1
                } else {
                    TrieId::EMPTY
                }
            }
            Self::Table {
                kind_to_slot,
                slots,
            } => kind_to_slot
                .get(usize::from(kind))
                .copied()
                .filter(|&slot| slot != u8::MAX)
                .and_then(|slot| slots.get(usize::from(slot)).copied())
                .unwrap_or(TrieId::EMPTY),
        }
    }
}

/// Same-node single-key discriminator behind `TrieNode::Split`.
#[derive(Clone, Debug)]
pub(crate) enum SplitKey {
    Tag(KindLut),
    Text(TextTrie),
    Op(TextTrie),
    ParentKind(KindLut),
    FirstByte {
        lut: Box<[u8; 128]>,
        buckets: Box<[TrieId]>,
        non_ascii: TrieId,
    },
}

/// One node stored contiguously inside `DirectProgram::trie_arena` (zero `Box<GuardedTrie>` hops).
#[derive(Clone, Debug)]
pub(crate) enum TrieNode {
    /// Inline fast-path leaf for a single clause (skips bit-scan loop & `fast_gates` table lookup).
    SingleLeaf {
        cid: u16,
        word: u16,
        bit: u64,
        gate: ClauseFastGate,
    },
    /// Multi-clause leaf bitmask.
    Leaf(ClauseSet),
    /// Single-key same-node discriminator (`Tag`, `Text`, `Op`, `ParentKind`, `FirstByte`).
    Split {
        live: ClauseSet,
        key: SplitKey,
        fallback: TrieId,
    },
    /// Direct `tree.field_child(cur, field)` dispatch with absent & wildcard branches.
    Field {
        live: ClauseSet,
        field: FieldCode,
        by_kind: KindLut,
        any_kind: TrieId,
        absent: TrieId,
        fallback: TrieId,
    },
    /// One `tree.children(cur)` scan dispatching all `has <narrow kinds>` clauses in one pass.
    ChildKind {
        live: ClauseSet,
        by_kind: KindLut,
        fallback: TrieId,
    },
    /// Return evaluation cursor from a matched field child back to the root node.
    ResetToRoot {
        live: ClauseSet,
        next: TrieId,
    },
}

pub(crate) const FG_HAS_MAX_END: u8 = 1 << 0;
pub(crate) const FG_HAS_FIRST_BYTE: u8 = 1 << 1;
pub(crate) const FG_HAS_NEEDLES: u8 = 1 << 2;
pub(crate) const FG_NEEDS_PREV: u8 = 1 << 3;
pub(crate) const FG_NEEDS_NEXT: u8 = 1 << 4;

/// Compact per-clause pre-matcher guard checked only on live clauses reaching a trie leaf.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ClauseFastGate {
    pub(crate) min_len: u16,
    pub(crate) needle_a: u8,
    pub(crate) needle_b: u8,
    pub(crate) flags: u8,
    pub(crate) max_end: u32,
}
