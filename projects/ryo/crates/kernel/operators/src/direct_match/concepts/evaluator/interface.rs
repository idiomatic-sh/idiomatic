//! Contract for evaluating post-structural conditions, extents, and policies on surviving hits.

use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectHitSink, DirectProgram, FileContext,
    LexicalNoNode, SourceBytes,
};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};

/// Incremental per-file streaming evaluator consuming bounded `HitSlab` chunks directly during walk passes.
pub trait EvalStreamServicePort<Node> {
    /// Evaluate one bounded chunk of Phase-1 structural hits before the caller clears `hits`,
    /// flushing finalized streamable hit batches directly into `sink`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, sink, or span errors.
    fn push_chunk<S>(&mut self, hits: &mut HitSlab<Node>, sink: &mut S) -> Result<(), WalkError>
    where
        S: DirectHitSink;

    /// Report whether any `AuditComments` clause hit was observed in pushed chunks or `final_hits`.
    fn has_audit_hits(&self, final_hits: &HitSlab<Node>) -> Flag;

    /// Build deduplicated per-rule probe hits for Phase-2 exclusion screening when audit clauses matched.
    fn audit_probe_rules(&self) -> Vec<DirectHit>;

    /// Evaluate one bounded chunk of Phase-2 exclusion hits into this stream's exclusion table.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn push_exclude_chunk(&mut self, hits: &HitSlab<Node>) -> Result<(), WalkError>;

    /// Report whether zero structural hits were observed across all pushed chunks and `final_hits`.
    fn is_empty_with(&self, final_hits: &HitSlab<Node>) -> Flag;

    /// Evaluate any remaining hits in `final_hits`, drain deferred windows/streams, flush full
    /// streamable batches into `sink`, and return remaining tail and buffered hits.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, sink, or span errors.
    fn finish<S>(
        self,
        final_hits: &mut HitSlab<Node>,
        sink: &mut S,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        S: DirectHitSink;
}

/// Incremental per-file streaming exclusion evaluator filtering `published` against bounded Phase-2 chunks.
pub trait ExcludeStreamServicePort<Node> {
    /// Evaluate one bounded chunk of Phase-2 exclusion hits into this stream's exclusion table.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn push_chunk(&mut self, hits: &HitSlab<Node>) -> Result<(), WalkError>;

    /// Evaluate any remaining hits in `final_hits` and remove all excluded entries from `published`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn finish(
        self,
        final_hits: &HitSlab<Node>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError>;
}

/// Incremental per-file streaming Stage-1 extraction evaluator consuming bounded `HitSlab` chunks.
pub trait ExtractStreamServicePort<Node> {
    /// Evaluate one bounded chunk of Stage-1 structural hits before the caller clears `hits`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn push_chunk(&mut self, hits: &mut HitSlab<Node>) -> Result<(), WalkError>;

    /// Report whether zero structural hits were observed across all pushed chunks and `final_hits`.
    fn is_empty_with(&self, final_hits: &HitSlab<Node>) -> Flag;

    /// Evaluate any remaining hits in `final_hits`, drain deferred windows/streams, and project rows.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn finish(self, final_hits: &mut HitSlab<Node>) -> Result<Vec<ExtractedRow>, WalkError>;
}

/// Per-file bound evaluator session borrowing live `tree` and injected policy.
pub trait EvaluatorSessionServicePort<Node> {
    /// Incremental streaming evaluator for Phase-1 match hits and optional audit-mode exclusions.
    type EvalStream<'s>: EvalStreamServicePort<Node>
    where
        Self: 's;

    /// Incremental streaming evaluator for Phase-2 exclusion hits.
    type ExcludeStream<'s>: ExcludeStreamServicePort<Node>
    where
        Self: 's;

    /// Incremental streaming evaluator for Stage-1 extraction hits.
    type ExtractStream<'s>: ExtractStreamServicePort<Node>
    where
        Self: 's;

    /// Begin a streaming Phase-1 evaluation session over `program`, `file`, and `source`.
    fn begin_evaluate<'s>(
        &'s self,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::EvalStream<'s>;

    /// Begin a streaming Phase-2 exclusion session over `program`, `file`, and `source`.
    fn begin_exclusions<'s>(
        &'s self,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::ExcludeStream<'s>;

    /// Begin a streaming Stage-1 extraction session over `program`, `specs`, `file`, and `source`.
    fn begin_extract<'s>(
        &'s self,
        program: &'s DirectProgram,
        specs: &'s [CompiledExtractSpec],
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::ExtractStream<'s>;

    /// Materialize lazy facts, evaluate conditions/windows, project extents, apply suppression, and emit deduplicated hits.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &mut HitSlab<Node>,
    ) -> Result<Vec<DirectHit>, WalkError>;

    /// Evaluate Phase-2 exclusion hits and remove matching entries from `published`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn apply_exclusions(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &HitSlab<Node>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError>;

    /// Evaluate surviving Stage-1 matches and project typed `ExtractedRow`s according to `specs`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn extract(
        &self,
        program: &DirectProgram,
        specs: &[CompiledExtractSpec],
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: &mut HitSlab<Node>,
    ) -> Result<Vec<ExtractedRow>, WalkError>;
}

/// Incremental per-file streaming evaluator for lexical-only rejected-file hits (`LexicalNoNode`).
pub trait LexicalEvalStreamServicePort {
    /// Evaluate one bounded chunk of lexical structural hits before the caller clears `hits`,
    /// flushing finalized streamable hit batches directly into `sink`.
    ///
    /// # Errors
    /// Propagates lexical token-fact, sink, or span errors.
    fn push_chunk<S>(
        &mut self,
        hits: &mut HitSlab<LexicalNoNode>,
        sink: &mut S,
    ) -> Result<(), WalkError>
    where
        S: DirectHitSink;

    /// Report whether zero lexical structural hits were observed across all chunks and `final_hits`.
    fn is_empty_with(&self, final_hits: &HitSlab<LexicalNoNode>) -> Flag;

    /// Evaluate any remaining hits in `final_hits`, apply comment directives, flush full
    /// streamable batches into `sink`, and return remaining tail hits.
    ///
    /// # Errors
    /// Propagates lexical token-fact, directive, sink, or span errors.
    fn finish<S>(
        self,
        final_hits: &mut HitSlab<LexicalNoNode>,
        sink: &mut S,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        S: DirectHitSink;
}

/// Evaluate pre-parse file gates and construct per-file post-structural evaluation sessions.
pub trait EvaluatorServicePort {
    /// Per-file session handle borrowing `&'a Self` and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: EvaluatorSessionServicePort<T::Node>
        + From<(&'a Self, &'a T)>
    where
        Self: 'a;

    /// Per-file lexical-only streaming evaluator borrowing `&'s Self` and `&'s L`.
    type LexicalStream<'s, L: LexicalFileServicePort + 's>: LexicalEvalStreamServicePort
    where
        Self: 's;

    /// Begin a streaming lexical-only evaluation session over `lexical`, `program`, `file`, and `source`.
    fn begin_lexical_evaluate<'s, L>(
        &'s self,
        lexical: &'s L,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self::LexicalStream<'s, L>
    where
        L: LexicalFileServicePort + 's;

    /// Evaluate file-only conditions and file-only `or` groups before parsing a file.
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag;
}
