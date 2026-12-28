//! Reusable worker-local tables and transient scratch for lazy `BindingTarget` resolution.

use super::super::super::constants::{
    SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP, SEMANTIC_SYMBOLS_SOFT_CAP,
};
use super::super::super::types::ScopedSpan;
use super::super::semantic_types::{BindingIdx, QualPrefix};
use super::collect::SlotInit;
use compact_str::CompactString;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ByteSpan;

/// Typed index into [`BindingInitTable::inits`] shared across chained assignment targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct InitId(pub(super) u32);

/// Typed index into [`BindingTargetTable::texts`] deduplicating resolved target strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct TargetTextId(pub(in super::super) u32);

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

    /// Push one `BindingInit` into the shared pool and return its `InitId`.
    pub(super) fn push_init(&mut self, init: BindingInit) -> InitId {
        let id = InitId(u32::try_from(self.inits.len()).unwrap_or(u32::MAX));
        self.inits.push(init);
        id
    }

    /// Look up the shared `(InitId, &BindingInit)` attached to `bid`.
    pub(super) fn get_by_binding(&self, bid: BindingIdx) -> InitLookup<'_> {
        let Some(&init_id) = self.by_binding.get(&bid) else {
            return InitLookup::Absent;
        };
        let Some(init) = usize::try_from(init_id.0)
            .ok()
            .and_then(|pos| self.inits.get(pos))
        else {
            return InitLookup::Absent;
        };
        InitLookup::Found(init_id, init)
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
pub(in super::super) struct TargetTextEntry {
    /// Shared import/builtin prefix handle (`QualPrefix::NONE` for un-prefixed bare identifiers).
    pub(in super::super) prefix: QualPrefix,
    /// Trailing dotted suffix (`attrs` for `Import`, `head[.attrs]` for `Builtin`, bare name for `NONE`).
    pub(in super::super) tail: CompactString,
}

/// Compact finalized stable target computed for an unreassigned Python lexical symbol.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum ResolvedBindingTarget {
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
pub(in super::super::super) struct BindingTargetTable {
    /// Deduplicated structured `(QualPrefix, tail)` target entries shared across aliases and assignments.
    pub(in super::super) texts: Vec<TargetTextEntry>,
    /// Compact per-`SymbolIdx` finalized targets.
    pub(in super::super) per_symbol: Vec<ResolvedBindingTarget>,
}

impl BindingTargetTable {
    /// Construct an empty reusable `BindingTargetTable` with zero eager heap allocations.
    pub(in super::super::super) const fn new_empty() -> Self {
        Self {
            texts: Vec::new(),
            per_symbol: Vec::new(),
        }
    }

    /// Clear per-file target entries and shrink oversized capacities back to bounded soft caps.
    pub(in super::super::super) fn reset_bounded(&mut self) {
        self.texts.clear();
        if self.texts.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.texts.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.per_symbol.clear();
        if self.per_symbol.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.per_symbol.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
    }

    /// Measure retained heap capacity bytes across reusable finalized target buffers (telemetry tests).
    #[cfg(test)]
    pub(in super::super::super) fn retained_capacity_bytes(&self) -> usize {
        self.texts
            .capacity()
            .saturating_mul(size_of::<TargetTextEntry>())
            .saturating_add(
                self.per_symbol
                    .capacity()
                    .saturating_mul(size_of::<ResolvedBindingTarget>()),
            )
    }

    /// Upper bound on retained `BindingTargetTable` bytes derived from soft caps (telemetry tests).
    #[cfg(test)]
    pub(in super::super::super) const fn soft_cap_bytes() -> usize {
        SEMANTIC_SYMBOLS_SOFT_CAP
            .saturating_mul(size_of::<TargetTextEntry>())
            .saturating_add(
                SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<ResolvedBindingTarget>()),
            )
    }

    /// Snapshot backing buffer addresses and capacities for steady-state reuse tests.
    #[cfg(test)]
    pub(in super::super::super) fn buffer_ptrs_and_caps(&self) -> (usize, usize, usize, usize) {
        (
            self.per_symbol.as_ptr().addr(),
            self.per_symbol.capacity(),
            self.texts.as_ptr().addr(),
            self.texts.capacity(),
        )
    }
}

/// Reusable worker-local transient scratch for building [`BindingTargetTable`] without per-file churn.
#[derive(Debug)]
pub(in super::super::super) struct BindingTargetScratch {
    /// Reusable deduplicated RHS initializer pool.
    pub(super) init_table: BindingInitTable,
    /// Reusable flat mapping from concrete `BindingIdx` to its shared RHS slot.
    pub(super) binding_links: Vec<(BindingIdx, usize)>,
    /// Reusable buffer for peeling `Expr::Attribute` segment names in reverse order.
    pub(super) attr_scratch: Vec<CompactString>,
    /// Reusable per-slot materialized `InitId` table.
    pub(super) slot_inits: Vec<SlotInit>,
    /// Reusable single-owner interner map from `TargetTextEntry` to `TargetTextId`.
    pub(super) text_intern: FxHashMap<TargetTextEntry, TargetTextId>,
    /// Reusable per-`InitId` cached qualified-name resolution.
    pub(super) init_qual_cache: Vec<CachedInitQual>,
    /// Reusable per-symbol memoization slots.
    pub(super) memo: Vec<MemoSlot>,
    /// Reusable per-symbol active visit epoch for `O(1)` unbounded cycle detection.
    pub(super) visit_mark: Vec<u32>,
    /// Reusable stack of leading pure-alias symbols eligible for path-compression memoization.
    pub(super) alias_path: Vec<usize>,
}

impl BindingTargetScratch {
    /// Construct empty reusable scratch with zero eager heap allocations.
    pub(in super::super::super) fn new() -> Self {
        Self {
            init_table: BindingInitTable::new(),
            binding_links: Vec::new(),
            attr_scratch: Vec::new(),
            slot_inits: Vec::new(),
            text_intern: FxHashMap::with_hasher(FxBuildHasher),
            init_qual_cache: Vec::new(),
            memo: Vec::new(),
            visit_mark: Vec::new(),
            alias_path: Vec::new(),
        }
    }

    /// Clear all transient build buffers and enforce bounded retained capacity.
    pub(in super::super::super) fn reset_bounded(&mut self) {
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
        self.text_intern.clear();
        if self.text_intern.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.text_intern.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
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

    /// Measure retained heap capacity bytes across all transient scratch containers (telemetry tests).
    #[cfg(test)]
    pub(in super::super::super) fn retained_capacity_bytes(&self) -> usize {
        self.init_table
            .inits
            .capacity()
            .saturating_mul(size_of::<BindingInit>())
            .saturating_add(
                self.init_table
                    .by_binding
                    .capacity()
                    .saturating_mul(size_of::<(BindingIdx, InitId)>()),
            )
            .saturating_add(
                self.binding_links
                    .capacity()
                    .saturating_mul(size_of::<(BindingIdx, usize)>()),
            )
            .saturating_add(
                self.attr_scratch
                    .capacity()
                    .saturating_mul(size_of::<CompactString>()),
            )
            .saturating_add(
                self.slot_inits
                    .capacity()
                    .saturating_mul(size_of::<SlotInit>()),
            )
            .saturating_add(
                self.text_intern
                    .capacity()
                    .saturating_mul(size_of::<(TargetTextEntry, TargetTextId)>()),
            )
            .saturating_add(
                self.init_qual_cache
                    .capacity()
                    .saturating_mul(size_of::<CachedInitQual>()),
            )
            .saturating_add(self.memo.capacity().saturating_mul(size_of::<MemoSlot>()))
            .saturating_add(self.visit_mark.capacity().saturating_mul(size_of::<u32>()))
            .saturating_add(
                self.alias_path
                    .capacity()
                    .saturating_mul(size_of::<usize>()),
            )
    }

    /// Upper bound on retained `BindingTargetScratch` bytes derived from soft caps (telemetry tests).
    #[cfg(test)]
    pub(in super::super::super) const fn soft_cap_bytes() -> usize {
        let by_binding_cap = SEMANTIC_BINDINGS_SOFT_CAP.saturating_mul(2_usize);
        let intern_cap = SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(2_usize);
        SEMANTIC_SYMBOLS_SOFT_CAP
            .saturating_mul(size_of::<BindingInit>())
            .saturating_add(by_binding_cap.saturating_mul(size_of::<(BindingIdx, InitId)>()))
            .saturating_add(
                SEMANTIC_BINDINGS_SOFT_CAP.saturating_mul(size_of::<(BindingIdx, usize)>()),
            )
            .saturating_add(SEMANTIC_AUX_SOFT_CAP.saturating_mul(size_of::<CompactString>()))
            .saturating_add(SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<SlotInit>()))
            .saturating_add(intern_cap.saturating_mul(size_of::<(TargetTextEntry, TargetTextId)>()))
            .saturating_add(SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<CachedInitQual>()))
            .saturating_add(SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<MemoSlot>()))
            .saturating_add(SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(SEMANTIC_AUX_SOFT_CAP.saturating_mul(size_of::<usize>()))
    }
}
