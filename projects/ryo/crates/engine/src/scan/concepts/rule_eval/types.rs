//! Per-rule evaluation context, lent numbered file bundle, and local emit request types.

use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::FileFactCache;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry,
};
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use ryo_language::{Bytes, FieldNames, FileCompleteness, SourcePath, Symbols};
use ryo_operators::{PlanNodeId, PreparedProgram};
use ryo_programs::BoundEmit;
use ryo_relations::{FileId, LanguageName, Symbol};
use ryo_symbols::Dictionary;
use ryo_table::{RowCount, Tables};
use ryo_tree::{FileTree, Presence};
use std::collections::BTreeMap;

/// Lent numbered file and symbol arena passed into rule evaluation.
pub(crate) struct LentFile<'a, F, I>
where
    F: FactAccess<I>,
{
    /// Finished file tree written by the walk.
    pub tree: &'a FileTree<I>,
    /// Per-element token words (`NO_SYMBOL` for non-leaves or omitted kinds).
    pub words: &'a [Symbol],
    /// Per-file dictionary for catalog fills and concrete renders.
    pub fact_words: &'a mut Dictionary<I>,
    /// Independent per-file dictionary for named relation rows.
    pub named_words: &'a mut Dictionary<I>,
    /// Field names of the language's tree vocabulary.
    pub fields: &'a FieldNames,
    /// Syntax and lexical completeness of the walk.
    pub completeness: FileCompleteness,
    /// Per-file notes written when requested.
    pub notes: &'a Bytes,
    /// Concrete fact source for filling, rendering, and named reads.
    pub facts: &'a mut F,
    /// Lent per-file symbol arena.
    pub symbols: &'a mut Symbols,
}

/// Bundled plan/node/restriction inputs for `RuleEvalService` execution helpers.
pub(crate) struct EvalNodeSpec<'a, S, I>
where
    S: Tables,
{
    /// Prepared merged operator graph.
    pub plan: &'a PreparedProgram,
    /// Target plan node ordinal.
    pub node: PlanNodeId,
    /// Initial incomplete reads computed before running.
    pub incomplete: &'a [IncompleteRead],
    /// Borrowed per-rule evaluation context.
    pub ctx: &'a NodeEvalContext<'a, S, I>,
    /// Shared per-file catalog relation cache.
    pub cache: &'a FileFactCache<S>,
}

/// Materialized cut crossing table and row count produced by `RuleEvalService::evaluate_cut_step`.
pub(crate) struct MaterializedCut<T> {
    /// Materialized store table for the crossing step.
    pub table: T,
    /// Number of rows in `table`.
    pub rows: RowCount,
}

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub(crate) struct NodeEvalContext<'a, S, I>
where
    S: Tables,
{
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source_bytes: FileBytes<'a>,
    /// Lent or empty syntax tree.
    pub tree: &'a FileTree<I>,
    /// File extent bounds.
    pub bounds: ExtentBounds,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Static per-language walk metadata.
    pub walk: &'a LanguageWalkSnapshot,
    /// Captured static catalog metadata.
    pub catalog: &'a CatalogSnapshot,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Group host tables keyed by [`HostSource`].
    pub hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources declared for the active binding.
    pub binding_hosted: &'a [HostSource],
    /// Language-declared named tables.
    pub named_tables: &'a [NamedEntry<S::Table>],
    /// Language-declared named table refusals.
    pub named_errors: &'a [NamedEntry<FileRefusal>],
    /// Selected project layout tables.
    pub project_tables: &'a [NamedEntry<S::Table>],
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
    /// Language classification of the visited file.
    pub file_language: FileLanguage,
}

/// Bundled plan, node, and evaluation context for one operator node evaluation.
pub(crate) struct NodeRunRequest<'a, S, I>
where
    S: Tables,
{
    /// Prepared merged operator graph.
    pub plan: &'a PreparedProgram,
    /// Target plan node ordinal.
    pub node: PlanNodeId,
    /// Borrowed per-rule evaluation context.
    pub ctx: &'a NodeEvalContext<'a, S, I>,
}

/// Bundled immutable request for publishing one evaluated file-local emit node.
pub(crate) struct LocalEmitRequest<'a, S, I>
where
    S: Tables,
{
    /// Prepared merged operator graph.
    pub plan: &'a PreparedProgram,
    /// Bound emit node, subject, and keys.
    pub emit_desc: &'a BoundEmit,
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Dependent partial reads observed while evaluating this rule.
    pub partials: Vec<PartialRead>,
    /// Borrowed per-rule evaluation context.
    pub ctx: &'a NodeEvalContext<'a, S, I>,
}
