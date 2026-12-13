//! Primary `Connection` contract and its handles: `Fillers`, `FactSource`, `FillItem`, and `KeyedFillItem`.

use super::concepts::vocabulary::types::WalkVocabulary;
use super::errors::WalkError;
use super::types::{
    Coverage, FactAnswer, FileCompleteness, FileRows, Fill, FillCompleteness, NamedRequest,
};
use crate::author::types::{ByteSlice, Bytes, FixedNames, FixedWord};
use instrumentation::Instruments;
use ryo_operators::{Demand, RenderOutcome, RenderRequest, TextCarriage};
use ryo_relations::syntax_error::SyntaxErrorRow;
use ryo_relations::{CatalogMembership, Column, FileId, Relation, RelationsItem, Rows};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{CellWord, TableFill};
use ryo_tree::{FileTree, KindBits};

/// Fact sources bound to a single worker's walk and instrumentation.
pub trait FileSources<W: Fillers> {
    /// Exposes lazy facts over a borrowed parse.
    fn file_source<'a, 'f>(
        &'a self,
        file: &'a mut W::File<'f>,
    ) -> impl FactSource<Instruments = W::Instruments> + 'a
    where
        'f: 'a;

    /// Binds the consumer for this visit without transferring ownership of the parse.
    fn bind<'v>(
        &'v self,
        consumer: &'v mut impl super::concepts::file_visit::interface::FileVisit<
            Instruments = W::Instruments,
        >,
    ) -> impl super::concepts::file_visit::interface::ParsedVisit<W> + 'v;
}

/// Helper operations called by language crates and macro expansions.
pub trait Connection {
    /// Returns the `TextId` of a language's fixed word (its place after the empty text).
    fn fixed(&self, names: &FixedNames, word: FixedWord) -> TextId;

    /// Emits `syntax-error` rows for every diagnostic recorded on `tree`.
    fn syntax_error_rows(
        &self,
        tree: &FileTree<impl Instruments>,
        file: FileId,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );

    /// Runs an unkeyed `FillItem` whole, reporting `Asked` or `Whole` per `demand`.
    fn filled<I>(
        &self,
        instruments: &impl Instruments,
        file: &mut <I::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<I::Walk as Fillers>::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        CatalogMembership: From<[I::Relation; 0]>;

    /// Runs a `KeyedFillItem`, dispatching to `fill_key` when `demand` names a declared key.
    fn filled_keyed<I>(
        &self,
        instruments: &impl Instruments,
        file: &mut <I::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<I::Walk as Fillers>::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: KeyedFillItem,
        CatalogMembership: From<[I::Relation; 0]>;
}

/// Expands one `Fillers` method for every `Filled` relation of the catalog.
macro_rules! filler_methods {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!($crate::filler_method, $module); )* )*
    };
}

/// Static syntax renderer implemented only by languages that support `render-syntax`.
///
/// Non-rendering languages set `type Renderer = NoSyntaxRenderer` on [`Fillers`], so the
/// `FileSource` wrapper enforces a single uniform `RenderOutcome::Unsupported` response without
/// per-adapter boilerplate or `NotApplicable`/`Unsupported` drift.
pub trait SyntaxRenderer<W: Fillers + ?Sized>: Send + Sync {
    /// Static rendering support declared by this renderer.
    const SUPPORT: super::types::RenderSupport;

    /// Renders one requested node in the given syntax context into `words`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if rendering fails due to a parser or language refusal.
    fn render(
        file: &mut W::File<'_>,
        request: RenderRequest<'_>,
        words: &mut Dictionary<W::Instruments>,
    ) -> Result<RenderOutcome, WalkError>;
}

/// Marker [`SyntaxRenderer`] for languages that do not implement syntax rendering.
///
/// When a [`Fillers`] implementation sets `type Renderer = NoSyntaxRenderer`, the `FileSource`
/// wrapper answers every render request uniformly with
/// `Ok(RenderOutcome::Unsupported(RenderReason::from(UNRENDERED_LANGUAGE_REASON)))`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSyntaxRenderer;

/// Writes the requested relations in order and returns one answer per relation.
pub type NamedWriter<W, Sink> = fn(
    &mut <W as Fillers>::File<'_>,
    NamedRequest<'_, '_, <W as Fillers>::Instruments>,
    &mut [&mut Sink],
) -> Vec<Result<FileRows, WalkError>>;

/// A walk either has no named relations or supplies their ordered batch writer.
/// The connection owns refusal for walks without named relations.
#[derive(Debug)]
pub enum NamedFills<W: Fillers + ?Sized, Sink: TableFill + ?Sized> {
    /// Refuse every requested relation without touching file state or output sinks.
    Unsupported,
    /// Dispatch to the walk's named relation writer.
    Provider(NamedWriter<W, Sink>),
}

/// Project notes computed from the parsed file alone.
pub type ParsedNoteWriter<W> = fn(&mut <W as Fillers>::File<'_>, &mut Bytes);

/// Project notes computed from the file and the original source and tree.
pub type SourceNoteWriter<W> = fn(
    &mut <W as Fillers>::File<'_>,
    &FileTree<<W as Fillers>::Instruments>,
    ByteSlice<'_>,
    &mut Bytes,
);

/// A walk declares the inputs its project note writer consumes.
#[derive(Debug)]
pub enum FileNotes<W: Fillers + ?Sized> {
    /// This walk contributes no notes. Preserve the caller's existing bytes.
    Absent,
    /// Append notes using the walk's parsed file.
    FromFile(ParsedNoteWriter<W>),
    /// Append notes using both the parsed file and the original tree and bytes.
    FromSource(SourceNoteWriter<W>),
}

/// Per-relation fills and per-file metadata implemented by every language walk.
pub trait Fillers: Send + Sync + 'static {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Language's per-file state lent for the duration of a file visit.
    type File<'f>: Send
    where
        Self: 'f;

    /// Static syntax renderer for this language, or [`NoSyntaxRenderer`] when unsupported.
    type Renderer: SyntaxRenderer<Self>;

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

    /// Returns the configured walk’s kinds, fields, and fixed names.
    fn vocabulary(&self) -> WalkVocabulary;
}

/// Lent per-file view through which the engine fills relations, renders findings, and reads notes.
pub trait FactSource {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: Instruments;
    /// Reports syntax and lexical completeness of the walked file.
    fn completeness(&self) -> FileCompleteness;

    /// Fills one catalog relation column-by-column into `out`.
    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary<Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn TableFill,
    ) -> FactAnswer;

    /// Reports whether file-wide fills are complete without eagerly building deferred semantic models.
    ///
    /// Per-relation partiality is reported lazily via `FactAnswer::Partial` when that relation is filled.
    fn fills_are_complete(&self) -> FillCompleteness;

    /// Writes each requested named relation into its matching sink.
    fn named(
        &mut self,
        request: NamedRequest<'_, '_, Self::Instruments>,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>>;

    /// Writes per-file notes into `out`.
    fn notes(&mut self, tree: &FileTree<Self::Instruments>, bytes: ByteSlice<'_>, out: &mut Bytes);

    /// Renders one requested node into `words`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if rendering fails due to a language error.
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary<Self::Instruments>,
    ) -> Result<RenderOutcome, WalkError>;
}

/// Collection-member item implemented by `fills!` for a whole-relation filler.
pub trait FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled by this item.
    type Relation: RelationsItem;

    /// Language walk whose per-file state this filler reads.
    type Walk: Fillers;

    /// Writes every row of `Self::Relation` for the open file.
    fn fill(
        instruments: &impl Instruments,
        file: &mut <Self::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<Self::Walk as Fillers>::Instruments>,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
    );
}

/// Collection-member item implemented by `fills!` when one or more key clauses are present.
pub trait KeyedFillItem: FillItem
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Columns for which this item provides a dedicated keyed fill body.
    const KEYS: &'static [Column];

    /// Writes only the rows whose `column` equals `key`.
    fn fill_key(
        instruments: &impl Instruments,
        file: &mut <Self::Walk as Fillers>::File<'_>,
        words: &mut Dictionary<<Self::Walk as Fillers>::Instruments>,
        column: Column,
        key: CellWord,
        rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
    );
}
