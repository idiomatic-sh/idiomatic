//! Reusable worker-local tables and transient scratch for lazy `BindingTarget` resolution.

use super::super::constants::{
    SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP, SEMANTIC_SYMBOLS_SOFT_CAP,
};
use super::super::types::ScopedSpan;
use super::semantic_types::{BindingIdx, QualPrefix};
use compact_str::CompactString;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ByteSpan;

/// Typed index into [`BindingInitTable::inits`] shared across chained assignment targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct InitId(pub(super) u32);

/// Typed index into [`BindingTargetTable::texts`] deduplicating resolved target strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct TargetTextId(pub(super) u32);

/// Index into the transient deduplicated RHS expression list during AST collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct RhsSlotIdx(pub(super) usize);

/// Dense symbol-table offset indexing `PySemantic::symbols` and per-symbol memo buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct SymbolPos(pub(super) usize);

/// Monotonic traversal epoch for O(1) cycle detection during alias-chain tracing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct VisitEpoch(pub(super) u32);

impl VisitEpoch {
    /// Initial unvisited marker value.
    pub(super) const ZERO: Self = Self(0_u32);
    /// First active epoch after wrapping around `u32::MAX`.
    pub(super) const ONE: Self = Self(1_u32);
}

/// Mapping from a concrete semantic binding site to its shared deduplicated RHS slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BindingLink {
    /// Concrete binding site in the semantic arena.
    pub(super) binding: BindingIdx,
    /// Shared RHS expression slot collected for this assignment or walrus target.
    pub(super) slot: RhsSlotIdx,
}

/// Finalized `InitId` recorded for each deduplicated RHS slot.
#[derive(Clone, Copy, Debug)]
pub(super) enum SlotInit {
    /// RHS expression does not represent a trackable binding target.
    Absent,
    /// RHS expression classified and stored at `InitId`.
    Stored(InitId),
}

/// Whether a lexical symbol is never reassigned or deleted after its initial binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingStability {
    /// Symbol has additional writes, deletions, or rebindings.
    Unstable,
    /// Symbol is bound once and never modified or deleted.
    Stable,
}

/// Memoization slot for iterative `O(N)` alias-chain resolution across all symbols.
#[derive(Clone, Copy, Debug)]
pub(super) enum MemoSlot {
    /// Symbol has not yet been finalized.
    Pending,
    /// Symbol resolved to a final [`ResolvedBindingTarget`].
    Done(ResolvedBindingTarget),
}

/// Captured `Name` / `Attribute` chain rooted at an `Expr::Name` for lazy qualified resolution.
#[derive(Clone, Debug)]
pub(super) struct QualChain {
    /// Root `Expr::Name` span within its owning AST.
    pub(super) head: ScopedSpan,
    /// Root identifier text.
    pub(super) head_name: CompactString,
    /// Trailing attribute segment names in source order (`[]` for bare `Expr::Name`).
    pub(super) attrs: Box<[CompactString]>,
}

/// Captured initializer shape for an assignment binding (`x = expr`, `x: T = expr`, `x := expr`).
#[derive(Clone, Debug)]
pub(super) enum BindingInit {
    /// Initialized from a `Name` or `Attribute` expression (possible alias or qualified symbol).
    Alias {
        /// Scoped span of the RHS expression.
        rhs: ScopedSpan,
        /// Captured `Name`/`Attribute` chain when rooted at an `Expr::Name`.
        chain: InitChain,
        /// Bare identifier spelling when the RHS is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a call expression whose callee is a `Name` or `Attribute`.
    Call {
        /// Scoped span of the callee expression.
        func: ScopedSpan,
        /// Captured `Name`/`Attribute` chain when rooted at an `Expr::Name`.
        chain: InitChain,
        /// Bare identifier spelling when the callee is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a string literal.
    StringLiteral(ByteSpan),
}

/// Shared pool of captured `BindingInit` descriptors so chained assignments retain `O(K + L)` bytes.
#[derive(Debug)]
pub(super) struct BindingInitTable {
    /// Deduplicated RHS initializer descriptors referenced by [`InitId`].
    pub(super) inits: Vec<BindingInit>,
    /// Mapping from concrete `BindingIdx` to its shared [`InitId`].
    pub(super) by_binding: FxHashMap<BindingIdx, InitId>,
}

impl BindingInitTable {
    /// Construct an empty `BindingInitTable`.
    pub(super) fn new() -> Self {
        Self {
            inits: Vec::new(),
            by_binding: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Push one `BindingInit` into the shared pool and return its [`SlotInit`].
    pub(super) fn push_init(&mut self, init: BindingInit) -> SlotInit {
        let Ok(raw) = u32::try_from(self.inits.len()) else {
            return SlotInit::Absent;
        };
        self.inits.push(init);
        SlotInit::Stored(InitId(raw))
    }

    /// Look up the shared `(InitId, &BindingInit)` attached to `bid`.
    pub(super) fn get_by_binding(&self, bid: BindingIdx) -> InitLookup<'_> {
        let Some(&init_id) = self.by_binding.get(&bid) else {
            return InitLookup::Absent;
        };
        let Ok(pos) = usize::try_from(init_id.0) else {
            return InitLookup::Absent;
        };
        match self.inits.get(pos) {
            Some(init) => InitLookup::Found(init_id, init),
            None => InitLookup::Absent,
        }
    }
}

/// Closed outcome of looking up a `BindingIdx` in [`BindingInitTable`].
pub(super) enum InitLookup<'a> {
    /// No trackable initializer recorded for this binding.
    Absent,
    /// Shared pool index and borrowed `BindingInit`.
    Found(InitId, &'a BindingInit),
}

/// Optional `QualChain` attached to an initializer expression (zero bare `Option`).
#[derive(Clone, Debug)]
pub(super) enum InitChain {
    /// Expression is not rooted at a simple `Expr::Name`.
    None,
    /// Expression chain rooted at an `Expr::Name`.
    Chain(QualChain),
}

/// Optional bare identifier spelling attached to a `Name` expression (zero bare `Option`).
#[derive(Clone, Debug)]
pub(super) enum DirectName {
    /// Expression is an attribute chain rather than a single bare name.
    None,
    /// Bare identifier text.
    Ident(CompactString),
}

/// Structured `O(1)`-prefix binding target text entry sharing `PySemantic`'s deduplicated module prefixes.
///
/// Stores ONLY the 4-byte `QualPrefix` handle plus the short trailing attribute suffix `tail`,
/// guaranteeing `O(K + L)` retained memory even for `K` distinct suffixes on a length-`L` module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TargetTextEntry {
    /// Shared import/builtin prefix handle (`QualPrefix::NONE` for un-prefixed bare identifiers).
    pub(super) prefix: QualPrefix,
    /// Trailing dotted suffix (`attrs` for `Import`, `head[.attrs]` for `Builtin`, bare name for `NONE`).
    pub(super) tail: CompactString,
}

/// Compact finalized stable target computed for an unreassigned Python lexical symbol.
#[derive(Clone, Copy, Debug)]
pub(super) enum ResolvedBindingTarget {
    /// Symbol is reassigned, deleted, or initialized from a non-target expression.
    Absent,
    /// Stable qualified/symbolic target name interned once in [`BindingTargetTable::texts`].
    Text(TargetTextId),
    /// Stable string literal initializer span.
    StringLiteral(ByteSpan),
}

/// Cached per-`InitId` qualified-name lookup avoiding repeated formatting across shared RHS targets.
#[derive(Clone, Copy, Debug)]
pub(super) enum CachedInitQual {
    /// Not yet evaluated.
    Unchecked,
    /// Qualified lookup produced no import/builtin name.
    Absent,
    /// Qualified lookup interned as `TargetTextId`.
    Text(TargetTextId),
}

/// Lazily built, worker-reusable `BindingTarget` table with structured `O(K + L)` prefix-shared target entries.
#[derive(Debug)]
pub(crate) struct BindingTargetTable {
    /// Deduplicated structured `(QualPrefix, tail)` target entries shared across aliases and assignments.
    pub(super) texts: Vec<TargetTextEntry>,
    /// Compact per-`SymbolIdx` finalized targets.
    pub(super) per_symbol: Vec<ResolvedBindingTarget>,
}

impl BindingTargetTable {
    /// Construct an empty reusable `BindingTargetTable` with zero eager heap allocations.
    pub(crate) const fn new_empty() -> Self {
        Self {
            texts: Vec::new(),
            per_symbol: Vec::new(),
        }
    }

    /// Clear per-file target entries and shrink oversized capacities back to bounded soft caps.
    pub(crate) fn reset_bounded(&mut self) {
        self.texts.clear();
        if self.texts.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.texts.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.per_symbol.clear();
        if self.per_symbol.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.per_symbol.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
    }
}

/// Typed 64-bit hash key indexing [`BindingTargetScratch::text_intern_heads`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct TargetEntryHash(pub(super) u64);

/// Intrusive collision-chain link inside [`BindingTargetScratch::text_intern_next`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetChainNext {
    /// End of bucket collision chain.
    End,
    /// Next entry in `BindingTargetTable::texts` sharing the same hash bucket.
    Entry(TargetTextId),
}

/// Reusable worker-local transient scratch for building [`BindingTargetTable`] without per-file churn.
#[derive(Debug)]
pub(crate) struct BindingTargetScratch {
    /// Reusable deduplicated RHS initializer pool.
    pub(super) init_table: BindingInitTable,
    /// Reusable flat mapping from concrete `BindingIdx` to its shared RHS slot.
    pub(super) binding_links: Vec<BindingLink>,
    /// Reusable buffer for peeling `Expr::Attribute` segment names in reverse order.
    pub(super) attr_scratch: Vec<CompactString>,
    /// Reusable per-slot materialized `InitId` table.
    pub(super) slot_inits: Vec<SlotInit>,
    /// Reusable zero-clone hash-bucket heads indexing into `BindingTargetTable::texts`.
    pub(super) text_intern_heads: FxHashMap<TargetEntryHash, TargetTextId>,
    /// Reusable collision-chain links parallel to `BindingTargetTable::texts`.
    pub(super) text_intern_next: Vec<TargetChainNext>,
    /// Reusable per-`InitId` cached qualified-name resolution.
    pub(super) init_qual_cache: Vec<CachedInitQual>,
    /// Reusable per-symbol memoization slots.
    pub(super) memo: Vec<MemoSlot>,
    /// Reusable per-symbol active visit epoch for `O(1)` unbounded cycle detection.
    pub(super) visit_mark: Vec<VisitEpoch>,
    /// Reusable stack of leading pure-alias symbols eligible for path-compression memoization.
    pub(super) alias_path: Vec<SymbolPos>,
}

impl BindingTargetScratch {
    /// Construct empty reusable scratch with zero eager heap allocations.
    pub(crate) fn new() -> Self {
        Self {
            init_table: BindingInitTable::new(),
            binding_links: Vec::new(),
            attr_scratch: Vec::new(),
            slot_inits: Vec::new(),
            text_intern_heads: FxHashMap::with_hasher(FxBuildHasher),
            text_intern_next: Vec::new(),
            init_qual_cache: Vec::new(),
            memo: Vec::new(),
            visit_mark: Vec::new(),
            alias_path: Vec::new(),
        }
    }

    /// Clear collection-phase buffers and enforce bounded retained capacities.
    pub(super) fn reset_collect_buffers(&mut self) {
        self.init_table.inits.clear();
        if self.init_table.inits.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.init_table.inits.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.init_table.by_binding.clear();
        if self.init_table.by_binding.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.init_table
                .by_binding
                .shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.binding_links.clear();
        if self.binding_links.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.binding_links.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.attr_scratch.clear();
        if self.attr_scratch.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.attr_scratch.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.slot_inits.clear();
        if self.slot_inits.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.slot_inits.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
    }

    /// Clear resolution-phase buffers and enforce bounded retained capacities.
    pub(super) fn reset_resolve_buffers(&mut self) {
        self.text_intern_heads.clear();
        if self.text_intern_heads.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.text_intern_heads.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.text_intern_next.clear();
        if self.text_intern_next.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.text_intern_next.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.init_qual_cache.clear();
        if self.init_qual_cache.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.init_qual_cache.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.memo.clear();
        if self.memo.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.memo.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.visit_mark.clear();
        if self.visit_mark.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.visit_mark.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.alias_path.clear();
        if self.alias_path.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.alias_path.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
    }

    /// Clear all transient build buffers and enforce bounded retained capacity.
    pub(crate) fn reset_bounded(&mut self) {
        self.reset_collect_buffers();
        self.reset_resolve_buffers();
    }

    /// Push `init` into `self.init_table` and record its resulting [`SlotInit`] at `slot`.
    pub(super) fn record_slot_init(&mut self, slot: RhsSlotIdx, init: BindingInit) {
        let slot_init = self.init_table.push_init(init);
        if let Some(entry) = self.slot_inits.get_mut(slot.0) {
            *entry = slot_init;
        }
    }
}

/// Co-mutated worker scratch and output table for lazy [`BindingTargetTable`] construction.
pub(in super::super) struct BindingTargetBuild<'a> {
    /// Reusable transient build scratch.
    pub(in super::super) scratch: &'a mut BindingTargetScratch,
    /// Reusable finalized target table populated in place.
    pub(in super::super) targets: &'a mut BindingTargetTable,
}
