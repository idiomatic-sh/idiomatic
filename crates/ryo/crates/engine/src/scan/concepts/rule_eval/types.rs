//! Per-rule evaluation context, lent numbered file bundle, and local emit request types.

use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot,
};
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use rustc_hash::FxHashMap;
use ryo_language::{FactSource, NumberedFile, SourcePath, Symbols};
use ryo_operators::{HostedNumber, PlanNodeId, PreparedProgram};
use ryo_programs::BoundEmit;
use ryo_relations::{FileId, LanguageName, RelationName};
use ryo_table::Tables;
use ryo_tree::{FileTree, Presence};
use std::collections::BTreeMap;

/// Lent numbered file and symbol arena passed into rule evaluation.
pub(crate) struct LentFile<'a, F>
where
    F: FactSource + ?Sized,
{
    /// Lent numbered file from `TypedReader::visit`.
    pub file: NumberedFile<'a, F>,
    /// Lent per-file symbol arena.
    pub symbols: &'a mut Symbols,
}

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub(crate) struct NodeEvalContext<'a, S>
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
    pub tree: &'a FileTree,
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
    /// Host tables by number.
    pub hosted: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
    /// Language-declared named tables.
    pub named_tables: &'a BTreeMap<String, S::Table>,
    /// Language-declared named table refusals.
    pub named_errors: &'a FxHashMap<RelationName, FileRefusal>,
    /// Selected project layout tables.
    pub project_tables: &'a BTreeMap<String, S::Table>,
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
}

/// Bundled plan, node, and evaluation context for one operator node evaluation.
pub(crate) struct NodeRunRequest<'a, S>
where
    S: Tables,
{
    /// Prepared merged operator graph.
    pub plan: &'a PreparedProgram,
    /// Target plan node ordinal.
    pub node: PlanNodeId,
    /// Borrowed per-rule evaluation context.
    pub ctx: &'a NodeEvalContext<'a, S>,
}

/// Bundled immutable request for publishing one evaluated file-local emit node.
pub(crate) struct LocalEmitRequest<'a, S>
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
    pub ctx: &'a NodeEvalContext<'a, S>,
}
