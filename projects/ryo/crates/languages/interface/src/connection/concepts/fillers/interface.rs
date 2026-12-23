//! Catalog providers and renderer capabilities.

use crate::author::types::{ByteSlice, Bytes};
use crate::connection::concepts::fillers::types::SyntaxRendering;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
};
use instrumentation::Instruments;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::{FileColumns, KindBits};

/// Expands one `FillersServicePort` method for every `Filled` relation of the catalog.
macro_rules! filler_methods {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!($crate::filler_method, $module); )* )*
    };
}

/// Writes the requested relations in order and returns one answer per relation.
pub type NamedWriter<W, Sink> = fn(
    &W,
    &mut <W as FillersServicePort>::File<'_>,
    NamedRequest<'_, '_>,
    &mut [&mut Sink],
) -> Vec<Result<FileRows, WalkError>>;

/// A walk either has no named relations or supplies their ordered batch writer.
/// The connection owns refusal for walks without named relations.
#[derive(Debug)]
pub enum NamedFills<W: FillersServicePort + ?Sized, Sink: TableFill + ?Sized> {
    /// Refuse every requested relation without touching file state or output sinks.
    Unsupported,
    /// Dispatch to the walk's named relation writer.
    Provider(NamedWriter<W, Sink>),
}

/// Project notes computed from the parsed file alone.
pub type ParsedNoteWriter<W> = fn(&W, &mut <W as FillersServicePort>::File<'_>, &mut Bytes);

/// Project notes computed from the file and the original source and tree.
pub type SourceNoteWriter<W> =
    fn(&W, &mut <W as FillersServicePort>::File<'_>, &FileColumns, ByteSlice<'_>, &mut Bytes);

/// A walk declares the inputs its project note writer consumes.
#[derive(Debug)]
pub enum FileNotes<W: FillersServicePort + ?Sized> {
    /// This walk contributes no notes. Preserve the caller's existing bytes.
    Absent,
    /// Append notes using the walk's parsed file.
    FromFile(ParsedNoteWriter<W>),
    /// Append notes using both the parsed file and the original tree and bytes.
    FromSource(SourceNoteWriter<W>),
}

/// Per-relation fills and per-file metadata implemented by every language walk.
pub trait FillersServicePort: Send + Sync + 'static {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Recorder bound to the worker that owns the relation readers.
    fn instruments(&self) -> &Self::Instruments;

    /// Language's per-file state lent for the duration of a file visit.
    type File<'f>: Send
    where
        Self: 'f;

    /// Static syntax renderer for this language, or [`NoSyntaxRenderer`](super::types::NoSyntaxRenderer) when unsupported.
    type Renderer: SyntaxRenderer<Self, Callback = SyntaxWriter<Self>>;

    ryo_relations::each_relation!(filler_methods);

    /// Reports whether the language read the file's syntax and lexical stream completely.
    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness;

    /// Answers whether this configured walk fills `relation`, never does, or defers elsewhere.
    fn coverage(&self, relation: Relation) -> Coverage;

    /// Reports whether file-wide fills are complete without eagerly building deferred semantic models.
    ///
    /// Language adapters MUST keep this check O(1) and non-filling (derived from syntax/parse
    /// completeness and already-known file state). Per-relation partiality is reported lazily via
    /// `rows.partial(...)` / `FactAnswer::Partial` when that specific relation is actually filled.
    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness;

    /// Chooses the named-relation capability once for this walk type.
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized;

    /// Declares which file inputs this walk uses to append project notes.
    fn notes(&self) -> FileNotes<Self>;

    /// Reports whether tokens of `kind` carry their source text.
    fn spells(&self, kind: KindBits) -> TextCarriage;

    /// Returns the configured walk's kinds, fields, and fixed names.
    fn vocabulary(&self) -> WalkVocabulary;
}

/// Render a single node using the worker's configured readers.
pub type SyntaxWriter<W> = fn(
    &W,
    &mut <W as FillersServicePort>::File<'_>,
    RenderRequest<'_>,
    &mut Dictionary,
) -> Result<RenderOutcome, WalkError>;

/// Static syntax renderer implemented only by languages that support `render-syntax`.
///
/// Non-rendering languages set `type Renderer = NoSyntaxRenderer` on `FillersServicePort`, so the
/// `ProviderFactSource` wrapper enforces a single uniform `RenderOutcome::Unsupported` response without
/// per-adapter boilerplate or `NotApplicable`/`Unsupported` drift.
pub trait SyntaxRenderer<W: ?Sized>: Send + Sync {
    /// Renderer chosen for this provider’s model.
    type Callback;
    /// Provider method, when this worker implements syntax rendering.
    const RENDER: SyntaxRendering<Self::Callback>;
}
