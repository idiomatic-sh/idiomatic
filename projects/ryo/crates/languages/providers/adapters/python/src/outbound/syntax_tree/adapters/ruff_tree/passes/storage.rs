//! Worker-local reusable parse, token-CSR, locate, semantic, and rendering scratch for `ruff_tree`.

use super::super::constants::{
    CHILD_SPANS_SOFT_CAP, TARGET_RENDER_BUF_SOFT_CAP, TEXT_SCRATCH_SOFT_CAP, TOKEN_CSR_SOFT_CAP,
    TOKEN_MERGED_SOFT_CAP,
};
use super::super::types::{
    ManifestDiagnostic, ParentNode, PyNode, RenderBuf, SlicePos, SourceText, TextScratch,
    TokenScratch,
};
use super::binding_target;
use super::binding_target_storage::{BindingTargetBuild, BindingTargetScratch, BindingTargetTable};
use super::dismantle::StringAnnotations;
use super::locate::{LocateCache, LocateScratch};
use super::reader_facts;
use super::semantic::{LastOccCache, OccLookup, PySemantic};
use super::semantic_types::{SemanticAnchor, SemanticScratch, SemanticTarget};
use super::tokens::{self, TokenEmitSink};
use ruff_python_ast::token::Token as RuffToken;
use ruff_python_ast::{Mod, PySourceType, PythonVersion};
use ruff_python_parser::Parsed;
use ryo_language::Offset;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeLookup, SemanticEdge, SyntaxToken, TokenSelection,
};

/// Worker-local reusable parse, token-CSR, locate, and semantic scratch retained across Python files.
#[derive(Debug)]
pub(crate) struct RuffTreeStorage {
    /// Reusable per-file token CSR index and child-span buffers.
    pub(crate) token_scratch: TokenScratch,
    /// Reusable finalized Python semantic lookup tables.
    pub(crate) semantic: PySemantic,
    /// Reusable transient semantic-driver scratch buffers.
    pub(crate) semantic_scratch: SemanticScratch,
    /// Reusable finalized `SyntaxProperty::BindingTarget` lookup table.
    pub(crate) binding_targets: BindingTargetTable,
    /// Reusable transient build scratch for `BindingTargetTable`.
    pub(crate) binding_target_scratch: BindingTargetScratch,
    /// Reusable `'static` hash maps and stacks for `semantic_edge` node location.
    pub(crate) locate_scratch: LocateScratch,
    /// Reusable on-demand formatting scratch for `with_fact_bytes(BindingTarget)`.
    pub(crate) target_render_buf: RenderBuf,
    /// Reusable worker-local UTF-8 scratch for `ExpressionKey`, `ConstantKey`, and `StringDecoded`.
    pub(crate) text_scratch: TextScratch,
}

impl RuffTreeStorage {
    /// Construct fresh worker-local storage with zero eager allocations.
    pub(crate) fn new() -> Self {
        Self {
            token_scratch: TokenScratch {
                child_spans: Vec::new(),
                merged_spans: Vec::new(),
                csr_offsets: Vec::new(),
                csr_spans: Vec::new(),
            },
            semantic: PySemantic::new_empty(),
            semantic_scratch: SemanticScratch::new(),
            binding_targets: BindingTargetTable::new_empty(),
            binding_target_scratch: BindingTargetScratch::new(),
            locate_scratch: LocateScratch::new(),
            target_render_buf: RenderBuf(Vec::new()),
            text_scratch: TextScratch(String::new()),
        }
    }

    /// Clear all per-file buffers and enforce bounded retained capacity before opening a new file.
    pub(crate) fn reset_for_file(&mut self) {
        self.token_scratch.child_spans.clear();
        if self.token_scratch.child_spans.capacity() > CHILD_SPANS_SOFT_CAP {
            self.token_scratch
                .child_spans
                .shrink_to(CHILD_SPANS_SOFT_CAP);
        }
        self.token_scratch.merged_spans.clear();
        if self.token_scratch.merged_spans.capacity() > TOKEN_MERGED_SOFT_CAP {
            self.token_scratch
                .merged_spans
                .shrink_to(TOKEN_MERGED_SOFT_CAP);
        }
        self.token_scratch.csr_offsets.clear();
        if self.token_scratch.csr_offsets.capacity() > 257_usize {
            self.token_scratch.csr_offsets.shrink_to(257_usize);
        }
        self.token_scratch.csr_spans.clear();
        if self.token_scratch.csr_spans.capacity() > TOKEN_CSR_SOFT_CAP {
            self.token_scratch.csr_spans.shrink_to(TOKEN_CSR_SOFT_CAP);
        }
        self.semantic.reset_bounded();
        self.semantic_scratch.reset_bounded();
        self.binding_targets.reset_bounded();
        self.binding_target_scratch.reset_bounded();
        self.locate_scratch.reset_bounded();
        self.target_render_buf.0.clear();
        if self.target_render_buf.0.capacity() > TARGET_RENDER_BUF_SOFT_CAP {
            self.target_render_buf
                .0
                .shrink_to(TARGET_RENDER_BUF_SOFT_CAP);
        }
        self.text_scratch.0.clear();
        if self.text_scratch.0.capacity() > TEXT_SCRATCH_SOFT_CAP {
            self.text_scratch.0.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
    }
}

/// Immutable per-file parsed context shared across `RuffTreeReader` operations.
#[derive(Clone, Copy)]
pub(crate) struct RuffFileContext<'ast> {
    /// Borrowed parsed module and pre-lexed token slice.
    pub(crate) parsed: &'ast Parsed<Mod>,
    /// Borrowed table of parsed PEP 484 stringized annotation sub-ASTs.
    pub(crate) annotations: &'ast StringAnnotations,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    pub(crate) source: SourceText<'ast>,
    /// Source byte length for root span.
    pub(crate) source_len: Offset,
    /// Ruff Python dialect (`PySourceType::Python` or `PySourceType::Stub`).
    pub(crate) source_type: PySourceType,
    /// Configured Python target version for semantic builtin resolution.
    pub(crate) target_version: PythonVersion,
    /// Validation error span when this file is an invalid `pyproject.toml` manifest.
    pub(crate) manifest_error: ManifestDiagnostic,
}

/// Per-file parse data passed to `SyntaxTreeViewServicePort::view`.
pub(in super::super) struct RuffViewSpec<'ast> {
    /// Immutable per-file parsed AST, annotations, source, and dialect context.
    pub(in super::super) file: RuffFileContext<'ast>,
    /// Worker-local reusable scratch buffers lent for the duration of this file walk.
    pub(in super::super) storage: &'ast mut RuffTreeStorage,
}

/// Borrowed inputs assembled by `RuffTreeViewService` to construct one `RuffTreeReader`.
pub(crate) struct RuffTreeInput<'ast, I, G> {
    /// Immutable per-file parsed AST, annotations, source, and dialect context.
    pub(crate) file: RuffFileContext<'ast>,
    /// Field-code encoder injected by the adapter.
    pub(crate) nodes: &'ast G,
    /// Exclusive measurement kit injected by the adapter.
    pub(crate) instruments: &'ast I,
    /// Worker-local reusable scratch buffers lent for this file walk.
    pub(crate) storage: &'ast mut RuffTreeStorage,
}

/// Per-file lexical token view data passed to `SyntaxTreeViewServicePort::lexical`.
pub(in super::super) struct RuffLexicalSpec<'ast> {
    /// Raw lexed token slice from `ruff_python_parser::Parsed<Mod>`.
    pub(in super::super) tokens: &'ast [RuffToken],
    /// Validated UTF-8 source text.
    pub(in super::super) source: SourceText<'ast>,
    /// Source byte length.
    pub(in super::super) source_len: Offset,
}

/// Borrowed inputs constructing one `RuffLexicalReader`.
pub(in super::super) struct RuffLexicalInput<'ast, I> {
    /// Raw lexed token slice from `ruff_python_parser::Parsed<Mod>`.
    pub(in super::super) tokens: &'ast [RuffToken],
    /// Validated UTF-8 source text.
    pub(in super::super) source: SourceText<'ast>,
    /// Source byte length.
    pub(in super::super) source_len: Offset,
    /// Exclusive measurement kit injected by the adapter.
    pub(in super::super) instruments: &'ast I,
}

/// Resolved Python source dialect paired with collected PEP 484 stringized annotations.
pub(in super::super) struct FileAnnotations {
    /// Ruff Python source dialect (`.py` vs `.pyi`).
    pub(in super::super) source_type: PySourceType,
    /// Collected per-file PEP 484 stringized annotation sub-ASTs.
    pub(in super::super) annotations: StringAnnotations,
}

/// Co-borrowed mutable worker scratch state held behind one `RefCell` on `RuffTreeReader`.
pub(in super::super) struct RuffReaderScratch<'ast> {
    /// Borrowed worker-local unified Python semantic tables.
    pub(in super::super) semantic: &'ast mut PySemantic,
    /// Borrowed worker-local transient semantic-driver scratch.
    pub(in super::super) semantic_scratch: &'ast mut SemanticScratch,
    /// Borrowed worker-local token CSR scratch buffers.
    pub(in super::super) token_scratch: &'ast mut TokenScratch,
    /// Per-file memoized target cache for `semantic_edge` span descent.
    pub(in super::super) locate_cache: LocateCache<'ast>,
    /// Borrowed worker-local finalized `BindingTarget` table.
    pub(in super::super) binding_targets: &'ast mut BindingTargetTable,
    /// Borrowed worker-local transient `BindingTarget` build scratch.
    pub(in super::super) binding_target_scratch: &'ast mut BindingTargetScratch,
    /// Borrowed worker-local scratch for rendering `BindingTarget` bytes.
    pub(in super::super) target_render_buf: &'ast mut RenderBuf,
    /// Borrowed worker-local UTF-8 scratch for local and qualified facts.
    pub(in super::super) text_scratch: &'ast mut TextScratch,
    /// Inline 1-entry cache for consecutive semantic occurrence queries on the same node.
    last_occ: LastOccCache,
}

impl<'ast> RuffReaderScratch<'ast> {
    /// Borrow every reusable scratch slot from `storage` for one file walk.
    pub(in super::super) fn from_storage(storage: &'ast mut RuffTreeStorage) -> Self {
        Self {
            semantic: &mut storage.semantic,
            semantic_scratch: &mut storage.semantic_scratch,
            token_scratch: &mut storage.token_scratch,
            locate_cache: LocateCache::new(&mut storage.locate_scratch),
            binding_targets: &mut storage.binding_targets,
            binding_target_scratch: &mut storage.binding_target_scratch,
            target_render_buf: &mut storage.target_render_buf,
            text_scratch: &mut storage.text_scratch,
            last_occ: LastOccCache::Empty,
        }
    }

    /// Populate `self.semantic` in place from `file`.
    pub(in super::super) fn build_semantic(
        &mut self,
        file: &RuffFileContext<'ast>,
    ) -> Result<(), WalkError> {
        self.semantic.build_into(
            file.parsed.syntax(),
            file.source_type,
            file.target_version,
            file.annotations,
            self.semantic_scratch,
        )?;
        self.last_occ = LastOccCache::Empty;
        Ok(())
    }

    /// Look up `target` through the inline 1-entry occurrence cache before probing `self.semantic`.
    #[inline]
    pub(in super::super) fn lookup_occ(&mut self, target: SemanticTarget) -> OccLookup {
        match self.last_occ {
            LastOccCache::Found(cached, occ) if cached == target => return OccLookup::Found(occ),
            LastOccCache::Absent(cached) if cached == target => return OccLookup::Absent,
            LastOccCache::Empty | LastOccCache::Found(_, _) | LastOccCache::Absent(_) => {}
        }
        let found = self.semantic.lookup_occ(target);
        self.last_occ = match found {
            OccLookup::Found(occ) => LastOccCache::Found(target, occ),
            OccLookup::Absent => LastOccCache::Absent(target),
        };
        found
    }

    /// Resolve a semantic edge anchor for `target` after probing `self.lookup_occ`.
    #[inline]
    pub(in super::super) fn resolve_anchor_for(
        &mut self,
        target: SemanticTarget,
        edge: SemanticEdge,
    ) -> SemanticAnchor {
        let occ = self.lookup_occ(target);
        self.semantic.semantic_anchor_for_occ(occ, edge)
    }

    /// Populate `self.binding_targets` in place from `file` and the built semantic tables.
    pub(in super::super) fn build_binding_targets(&mut self, file: &RuffFileContext<'ast>) {
        binding_target::build_lazy_targets_into(
            file.parsed.syntax(),
            file.annotations,
            self.semantic,
            BindingTargetBuild {
                scratch: self.binding_target_scratch,
                targets: self.binding_targets,
            },
        );
    }

    /// Take the reusable UTF-8 text scratch out of `self` without holding a borrow.
    #[inline]
    pub(in super::super) fn take_text_scratch(&mut self) -> TextScratch {
        TextScratch(core::mem::take(&mut self.text_scratch.0))
    }

    /// Return `scratch` to `self` with bounded retained capacity.
    #[inline]
    pub(in super::super) fn restore_text_scratch(&mut self, mut scratch: TextScratch) {
        scratch.0.clear();
        if scratch.0.capacity() > TEXT_SCRATCH_SOFT_CAP {
            scratch.0.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
        *self.text_scratch = scratch;
    }

    /// Take the reusable `BindingTarget` render buffer out of `self`.
    #[inline]
    pub(in super::super) fn take_render_buf(&mut self) -> RenderBuf {
        RenderBuf(core::mem::take(&mut self.target_render_buf.0))
    }

    /// Return `buf` to `self` with bounded retained capacity.
    #[inline]
    pub(in super::super) fn restore_render_buf(&mut self, mut buf: RenderBuf) {
        buf.0.clear();
        if buf.0.capacity() > TARGET_RENDER_BUF_SOFT_CAP {
            buf.0.shrink_to(TARGET_RENDER_BUF_SOFT_CAP);
        }
        *self.target_render_buf = buf;
    }

    /// Emit direct node tokens using `self.token_scratch`.
    #[inline]
    pub(in super::super) fn emit_node_tokens(
        &mut self,
        file: &RuffFileContext<'ast>,
        node: PyNode<'ast>,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if matches!(node.parent, ParentNode::Root)
            && let ManifestDiagnostic::Invalid(span) = file.manifest_error
        {
            tokens::push_manifest_error_token(span, selection, out);
            return;
        }
        let raw_span = reader_facts::raw_node_span(node, file.source_len);
        let tok_slice = reader_facts::node_tokens(node, file.parsed, file.annotations);
        let out_start = SlicePos(out.len());
        let mut sink = TokenEmitSink {
            scratch: self.token_scratch,
            out,
        };
        sink.push_node_tokens(node, tok_slice, raw_span, selection);
        reader_facts::finalize_sub_ast_tokens(node.origin, file.annotations, out_start, sink.out);
    }

    /// Emit span tokens using `self.token_scratch`.
    #[inline]
    pub(in super::super) fn emit_span_tokens(
        &mut self,
        file: &RuffFileContext<'ast>,
        node: PyNode<'ast>,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if let ManifestDiagnostic::Invalid(err_span) = file.manifest_error {
            let span = reader_facts::node_span(node, file.source_len, file.annotations);
            if u32::from(err_span.start) >= u32::from(span.start)
                && u32::from(err_span.end) <= u32::from(span.end)
            {
                tokens::push_manifest_error_token(err_span, selection, out);
            }
            return;
        }
        let raw_span = reader_facts::raw_node_span(node, file.source_len);
        let tok_slice = reader_facts::node_tokens(node, file.parsed, file.annotations);
        let out_start = SlicePos(out.len());
        let mut sink = TokenEmitSink {
            scratch: self.token_scratch,
            out,
        };
        sink.push_span_tokens(node, tok_slice, raw_span, file.annotations, selection);
        reader_facts::finalize_sub_ast_tokens(node.origin, file.annotations, out_start, sink.out);
    }

    /// Locate a resolved semantic anchor target and collect its ancestors via `self.locate_cache`.
    #[inline]
    pub(in super::super) fn locate_anchor_with_ancestors(
        &mut self,
        root: PyNode<'ast>,
        file: &RuffFileContext<'ast>,
        target: SemanticTarget,
        ancestors: &mut Vec<PyNode<'ast>>,
    ) -> NodeLookup<PyNode<'ast>> {
        self.locate_cache.locate_node_with_ancestors(
            root,
            file.source_len,
            file.annotations,
            target,
            ancestors,
        )
    }
}
