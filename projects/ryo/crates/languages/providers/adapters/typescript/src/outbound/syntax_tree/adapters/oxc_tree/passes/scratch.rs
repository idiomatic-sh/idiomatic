//! Worker-local storage, per-file reader scratch, and adapter input/output view types.

use super::super::constants::{
    ACCESS_COUNTS_RETAIN_CAP, FLOW_REGIONS_RETAIN_CAP, PURE_CACHE_RETAIN_CAP,
    REGEX_CACHE_RETAIN_CAP, TEXT_SCRATCH_RETAIN_BYTES, TOKEN_SCRATCH_RETAIN_CAP,
};
use super::super::types::{
    AccessCounts, CachedPattern, ContextRange, NodeIdx, NodeKey, OxcExpressionEffect, OxcNode,
    OxcSpanBounds, SourceText, TextScratch, TokenScratch, TriviaEntry,
};
use super::binding_nodes::BindingFilterCtx;
use super::expressions::EffectTask;
use super::expressions_key::HashTask;
use super::imports::QNAME_PARTS_RETAIN_CAP;
use super::semantics_locate::LocateCache;
use oxc_allocator::{Address, Allocator};
use oxc_parser::ParserReturn;
use oxc_semantic::{Scoping, Semantic};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::FlowRegion;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, KindMask, SyntaxFactBytes,
};

/// Reusable non-`'ast` worker-local buffers retained and capped across files.
pub(crate) struct OxcTreeScratch {
    /// Bounded reusable UTF-8 scratch buffer for `QualifiedName`, `StaticName`, and `BindingTarget`.
    pub text_scratch: TextScratch,
    /// Memoized per-symbol read/write totals for the active `Scoping`.
    pub access_counts: AccessCounts,
    /// Sorted non-empty child byte ranges for `push_node_tokens`.
    pub child_spans: Vec<OxcSpanBounds>,
    /// Contextual lexical refinement ranges for `push_node_tokens`.
    pub contexts: Vec<ContextRange>,
    /// Comment and hashbang trivia buffer for `push_node_tokens`.
    pub trivia: Vec<TriviaEntry>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address.
    pub pure_cache: FxHashMap<Address, OxcExpressionEffect>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)`.
    pub regex_cache: FxHashMap<NodeKey, CachedPattern>,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx`.
    pub flow_regions: FxHashMap<NodeIdx, FlowRegion>,
}

/// Reusable per-worker Oxc parser arena and scratch buffers capped across files.
pub(crate) struct OxcTreeStorage {
    /// Arena reset and capped after every file parse.
    pub allocator: Allocator,
    /// Worker-local non-`'ast` buffers reused across files.
    pub scratch: OxcTreeScratch,
}

/// Lazy `Scoping`-only semantic model built on first binding/edge query when no full model exists.
pub(in super::super) enum LazyScoping<'ast> {
    /// No scoping model has been constructed yet.
    Unbuilt,
    /// Lazily constructed `Scoping`-only `Semantic` (`with_build_nodes(false)`, `with_cfg(false)`).
    Built(Box<Semantic<'ast>>),
}

/// Per-file parse inputs passed to `OxcTreeSessionService::view`.
pub(in super::super) struct OxcViewSpec<'ast> {
    /// Parsed Oxc program and optional tokens.
    pub parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena.
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    pub absent_nodes: KindMask,
    /// Worker-local reusable non-`'ast` scratch buffers lent for this file walk.
    pub scratch: &'ast mut OxcTreeScratch,
}

/// Borrowed inputs used to construct a live read-only `OxcTreeReader`.
pub(in super::super) struct OxcTreeInput<'ast, I, D> {
    /// Parsed Oxc program and optional tokens.
    pub parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena (used for regex ASTs when queried).
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    pub absent_nodes: KindMask,
    /// Disjoint recorder.
    pub instruments: &'ast I,
    /// Numeric literal exactness decoder.
    pub decoder: &'ast D,
    /// Worker-local reusable non-`'ast` scratch buffers lent for this file walk.
    pub scratch: &'ast mut OxcTreeScratch,
}

/// Resolved UTF-8 bytes for `QualifiedName` helpers without threading callbacks.
pub(in super::super) enum OxcFactBytes<'ast> {
    /// Property is absent or non-textual for this node.
    Absent,
    /// Borrowed slice directly from the source text, arena, or static constant.
    Borrowed(SourceText<'ast>),
    /// Formatted value in worker-local `TextScratch` (caller restores buffer after inspecting).
    Scratch(TextScratch),
}

/// Consolidated per-file mutable scratch borrowed inside `OxcTreeReader` under a single `RefCell`.
pub(in super::super) struct OxcReaderScratch<'ast> {
    /// Memoized per-symbol read/write totals for the active `Scoping` (worker-local).
    pub access_counts: &'ast mut AccessCounts,
    /// Reusable member-segment scratch buffer for `QualifiedName` extraction.
    pub qname_parts: Vec<SourceText<'ast>>,
    /// Bounded reusable worker-local UTF-8 scratch buffer (`QualifiedName`, `StaticName`, `BindingTarget`).
    pub text_scratch: &'ast mut TextScratch,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx` (worker-local).
    pub flow_regions: &'ast mut FxHashMap<NodeIdx, FlowRegion>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)` (worker-local).
    pub regex_cache: &'ast mut FxHashMap<NodeKey, CachedPattern>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address (worker-local).
    pub pure_cache: &'ast mut FxHashMap<Address, OxcExpressionEffect>,
    /// Reusable scratch buffer for `expression_key` / `expression_effect` walks.
    pub expr_scratch: Vec<OxcNode<'ast>>,
    /// Reusable explicit worklist stack for `expression_effect` walks.
    pub effect_stack: Vec<EffectTask<'ast>>,
    /// Reusable explicit worklist stack for `expression_key` walks.
    pub expr_key_stack: Vec<HashTask<'ast>>,
    /// Reusable scratch buffers for `push_node_tokens`.
    pub token_scratch: TokenScratch<'ast>,
    /// Per-file memoized target cache for `semantic_edge` span descent.
    pub locate_cache: LocateCache<'ast>,
}

impl<'ast> OxcReaderScratch<'ast> {
    /// Bind worker-local scratch into per-file reader scratch.
    pub(in super::super) fn bind(scratch: &'ast mut OxcTreeScratch) -> Self {
        Self {
            access_counts: &mut scratch.access_counts,
            qname_parts: Vec::new(),
            text_scratch: &mut scratch.text_scratch,
            flow_regions: &mut scratch.flow_regions,
            regex_cache: &mut scratch.regex_cache,
            pure_cache: &mut scratch.pure_cache,
            expr_scratch: Vec::new(),
            effect_stack: Vec::new(),
            expr_key_stack: Vec::new(),
            token_scratch: TokenScratch {
                child_nodes: Vec::new(),
                child_spans: &mut scratch.child_spans,
                contexts: &mut scratch.contexts,
                trivia: &mut scratch.trivia,
            },
            locate_cache: LocateCache::empty(),
        }
    }

    /// Take the reusable worker-local UTF-8 scratch buffer out of `self` (zero borrow across callbacks).
    #[inline]
    pub(in super::super) fn take_text_scratch(&mut self) -> TextScratch {
        TextScratch(core::mem::take(&mut self.text_scratch.0))
    }

    /// Return a UTF-8 formatting buffer to `self.text_scratch` with bounded retained capacity.
    #[inline]
    pub(in super::super) fn restore_text_scratch(&mut self, mut scratch: TextScratch) {
        scratch.0.clear();
        if scratch.0.capacity() > TEXT_SCRATCH_RETAIN_BYTES {
            scratch.0.shrink_to(TEXT_SCRATCH_RETAIN_BYTES);
        }
        *self.text_scratch = scratch;
    }

    /// Convert a resolved `OxcFactBytes` into `SyntaxFactBytes`, restoring any borrowed text scratch.
    #[inline]
    pub(in super::super) fn into_syntax_fact_bytes(
        &mut self,
        resolved: OxcFactBytes<'ast>,
    ) -> SyntaxFactBytes<'ast> {
        match resolved {
            OxcFactBytes::Absent => SyntaxFactBytes::Absent,
            OxcFactBytes::Borrowed(text) => {
                SyntaxFactBytes::Borrowed(ByteSlice::from(text.0.as_bytes()))
            }
            OxcFactBytes::Scratch(text) => {
                let result = SyntaxFactBytes::from(text.0.as_str());
                self.restore_text_scratch(text);
                result
            }
        }
    }

    /// Clear `qname_parts` and shrink oversized capacity back to `QNAME_PARTS_RETAIN_CAP`.
    #[inline]
    pub(in super::super) fn reset_qname_parts(&mut self) {
        self.qname_parts.clear();
        if self.qname_parts.capacity() > QNAME_PARTS_RETAIN_CAP {
            self.qname_parts.shrink_to(QNAME_PARTS_RETAIN_CAP);
        }
    }

    /// Clear symbol-indexed caches when upgrading from `LazyScoping` to full `Semantic`.
    pub(in super::super) fn clear_symbol_caches(&mut self) {
        self.access_counts.reads.clear();
        self.access_counts.reads.shrink_to(0);
        self.access_counts.writes.clear();
        self.access_counts.writes.shrink_to(0);
        self.locate_cache.clear_symbol_caches();
    }

    /// Collect binding nodes matching `filter` using `scoping` and this scratch's caches.
    pub(in super::super) fn collect_binding_nodes(
        &mut self,
        scoping: &Scoping,
        root: OxcNode<'ast>,
        source_len: Offset,
        filter: BindingNodeFilter,
        out: &mut Vec<OxcNode<'ast>>,
    ) {
        let mut ctx = BindingFilterCtx {
            scoping,
            root,
            source_len,
            counts: self.access_counts,
            locate_cache: &mut self.locate_cache,
        };
        ctx.collect(filter, out);
    }
}

/// Construct empty worker-local scratch with zero eager heap allocations.
pub(in super::super) fn new_scratch() -> OxcTreeScratch {
    OxcTreeScratch {
        text_scratch: TextScratch(String::new()),
        access_counts: AccessCounts {
            reads: Vec::new(),
            writes: Vec::new(),
        },
        child_spans: Vec::new(),
        contexts: Vec::new(),
        trivia: Vec::new(),
        pure_cache: FxHashMap::with_hasher(FxBuildHasher),
        regex_cache: FxHashMap::with_hasher(FxBuildHasher),
        flow_regions: FxHashMap::with_hasher(FxBuildHasher),
    }
}

/// Clear all per-file scratch buffers and shrink oversized capacities back to soft caps.
pub(in super::super) fn reset_scratch(scratch: &mut OxcTreeScratch) {
    scratch.text_scratch.0.clear();
    if scratch.text_scratch.0.capacity() > TEXT_SCRATCH_RETAIN_BYTES {
        scratch.text_scratch.0.shrink_to(TEXT_SCRATCH_RETAIN_BYTES);
    }
    scratch.access_counts.reads.clear();
    if scratch.access_counts.reads.capacity() > ACCESS_COUNTS_RETAIN_CAP {
        scratch
            .access_counts
            .reads
            .shrink_to(ACCESS_COUNTS_RETAIN_CAP);
    }
    scratch.access_counts.writes.clear();
    if scratch.access_counts.writes.capacity() > ACCESS_COUNTS_RETAIN_CAP {
        scratch
            .access_counts
            .writes
            .shrink_to(ACCESS_COUNTS_RETAIN_CAP);
    }
    scratch.child_spans.clear();
    if scratch.child_spans.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
        scratch.child_spans.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
    }
    scratch.contexts.clear();
    if scratch.contexts.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
        scratch.contexts.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
    }
    scratch.trivia.clear();
    if scratch.trivia.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
        scratch.trivia.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
    }
    scratch.pure_cache.clear();
    if scratch.pure_cache.capacity() > PURE_CACHE_RETAIN_CAP {
        scratch.pure_cache.shrink_to(PURE_CACHE_RETAIN_CAP);
    }
    scratch.regex_cache.clear();
    if scratch.regex_cache.capacity() > REGEX_CACHE_RETAIN_CAP {
        scratch.regex_cache.shrink_to(REGEX_CACHE_RETAIN_CAP);
    }
    scratch.flow_regions.clear();
    if scratch.flow_regions.capacity() > FLOW_REGIONS_RETAIN_CAP {
        scratch.flow_regions.shrink_to(FLOW_REGIONS_RETAIN_CAP);
    }
}
