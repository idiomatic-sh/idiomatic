//! Contract for evaluating post-structural conditions, extents, and policies on surviving hits.

use crate::compare::schema::{CompiledExtractSpec, ExtractedRowList};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::vm_ir::schema::{LexicalNoNode, SourceBytes};
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectHitList, DirectProgram, FileContext,
};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_relations::table::types::Count;

/// Finalized findings and per-rule counts already flushed to the streaming sink during evaluation.
#[derive(Debug)]
pub struct EvalFinishOutcome {
    /// Deduplicated tail and non-streamable findings remaining at file end.
    pub hits: Vec<DirectHit>,
    /// Per-rule count of finalized hits already flushed directly to the bound streaming sink.
    pub streamed_counts: Vec<Count>,
}

/// Borrowed per-file inputs for opening a Phase-1, Phase-2, or lexical evaluator stream.
#[derive(Clone, Copy, Debug)]
pub struct EvalStreamInput<'s> {
    /// Compiled pack program being evaluated.
    pub program: &'s DirectProgram,
    /// File path and attribute metadata.
    pub file: FileContext<'s>,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'s>,
}

/// Borrowed per-file inputs for opening a Stage-1 extraction evaluator stream.
#[derive(Clone, Copy, Debug)]
pub struct ExtractStreamInput<'s> {
    /// Compiled pack program being evaluated.
    pub program: &'s DirectProgram,
    /// Per-clause column extraction specifications.
    pub specs: &'s [CompiledExtractSpec],
    /// File path and attribute metadata.
    pub file: FileContext<'s>,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'s>,
}

/// Mode-tagged per-file inputs for opening a syntax-tree evaluator stream.
#[derive(Clone, Copy, Debug)]
pub enum EvaluatorStreamTarget<'s> {
    /// Phase-1 matching with optional audit-mode exclusions and chunk streaming into the bound sink.
    Evaluate(EvalStreamInput<'s>),
    /// Standalone Phase-2 exclusion pass.
    Exclude(EvalStreamInput<'s>),
    /// Stage-1 summary row extraction pass.
    Extract(ExtractStreamInput<'s>),
}

/// Incremental per-file streaming evaluator consuming bounded `MatchedHits` chunks directly during walk passes.
pub trait EvaluatorStreamServicePort<Node> {
    /// Evaluate one bounded chunk of Phase-1 structural hits before the caller clears `hits`,
    /// flushing finalized streamable hit batches directly into the bound hit sink.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, sink, or span errors.
    fn push_eval_chunk(&mut self, hits: &mut MatchedHits<Node>) -> Result<(), WalkError>;

    /// Report whether any `AuditComments` clause hit was observed in pushed chunks or `final_hits`.
    fn has_audit_hits(&self, final_hits: &MatchedHits<Node>) -> Flag;

    /// Build deduplicated per-rule probe hits for Phase-2 exclusion screening when audit clauses matched.
    fn audit_probe_rules(&self) -> DirectHitList;

    /// Evaluate one bounded chunk of Phase-2 exclusion hits into this stream's exclusion table.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn push_exclude_chunk(&mut self, hits: &MatchedHits<Node>) -> Result<(), WalkError>;

    /// Report whether zero Phase-1 structural hits were observed across all pushed chunks and `final_hits`.
    fn is_eval_empty_with(&self, final_hits: &MatchedHits<Node>) -> Flag;

    /// Evaluate any remaining Phase-1 hits in `final_hits`, drain deferred windows/streams, flush full
    /// streamable batches into the bound hit sink, and return remaining tail and buffered hits.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, sink, or span errors.
    fn finish_eval(
        self,
        final_hits: &mut MatchedHits<Node>,
    ) -> Result<EvalFinishOutcome, WalkError>;

    /// Evaluate any remaining Phase-2 exclusion hits in `final_hits` and remove excluded entries from `published`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn finish_exclude(
        self,
        final_hits: &MatchedHits<Node>,
        published: &mut DirectHitList,
    ) -> Result<(), WalkError>;

    /// Evaluate one bounded chunk of Stage-1 extraction hits before the caller clears `hits`.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn push_extract_chunk(&mut self, hits: &mut MatchedHits<Node>) -> Result<(), WalkError>;

    /// Report whether zero Stage-1 extraction hits were observed across all pushed chunks and `final_hits`.
    fn is_extract_empty_with(&self, final_hits: &MatchedHits<Node>) -> Flag;

    /// Evaluate any remaining Stage-1 hits in `final_hits`, drain deferred windows/streams, and project rows.
    ///
    /// # Errors
    /// Propagates tree fact, flow-graph, or span errors.
    fn finish_extract(
        self,
        final_hits: &mut MatchedHits<Node>,
    ) -> Result<ExtractedRowList, WalkError>;
}

/// Incremental per-file streaming evaluator for lexical-only rejected-file hits (`LexicalNoNode`).
pub trait LexicalEvalStreamServicePort {
    /// Evaluate one bounded chunk of lexical structural hits before the caller clears `hits`,
    /// flushing finalized streamable hit batches directly into the bound hit sink.
    ///
    /// # Errors
    /// Propagates lexical token-fact, sink, or span errors.
    fn push_lexical_chunk(
        &mut self,
        hits: &mut MatchedHits<LexicalNoNode>,
    ) -> Result<(), WalkError>;

    /// Report whether zero lexical structural hits were observed across all chunks and `final_hits`.
    fn is_lexical_empty_with(&self, final_hits: &MatchedHits<LexicalNoNode>) -> Flag;

    /// Evaluate any remaining hits in `final_hits`, apply comment directives, flush full
    /// streamable batches into the bound hit sink, and return remaining tail hits.
    ///
    /// # Errors
    /// Propagates lexical token-fact, directive, sink, or span errors.
    fn finish_lexical(
        self,
        final_hits: &mut MatchedHits<LexicalNoNode>,
    ) -> Result<EvalFinishOutcome, WalkError>;
}

/// Evaluate pre-parse file gates and construct per-file post-structural evaluation streams.
pub trait EvaluatorServicePort {
    /// Instrumentation kit retained by this evaluator for per-stream timing and measurement.
    type Kit: Instruments;

    /// Flow-graph reachability port retained by this evaluator for `MatchValue::Path` conditions.
    type Reachability: FlowReachabilityServicePort;

    /// Incremental streaming evaluator bound to `&'s Self`, `&'s T`, target mode, and hit callback `F`.
    type Stream<
        's,
        T: SyntaxTreeServicePort + 's,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 's,
    >: EvaluatorStreamServicePort<T::Node>
        + From<(&'s Self, &'s T, EvaluatorStreamTarget<'s>, &'s mut F)>
    where
        Self: 's;

    /// Per-file lexical-only streaming evaluator borrowing `&'s Self`, `&'s L`, and hit callback `F`.
    type LexicalStream<
        's,
        L: LexicalFileServicePort + 's,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 's,
    >: LexicalEvalStreamServicePort
        + From<(&'s Self, &'s L, EvalStreamInput<'s>, &'s mut F)>
    where
        Self: 's;

    /// Borrow the injected instrumentation kit for per-file stream construction.
    fn kit(&self) -> &Self::Kit;

    /// Borrow the injected flow-graph reachability port for per-file stream construction.
    fn reachability(&self) -> &Self::Reachability;

    /// Evaluate file-only conditions and file-only `or` groups before parsing a file.
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag;
}
