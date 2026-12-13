//! `NumberedWalk` constructor, `WalkEngine`, `TypedReader`, `NumberedReader`, and `token_spelling`.

use super::constants::{
    PROJECTIONS, RETAIN_NOTES_BYTES, RETAIN_WORDS, TRIGGER_NOTES_BYTES, TRIGGER_WORDS,
};
use super::types::{ClosureConsumer, Lend, NumberedPorts, TypedWalkReader};
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::concepts::token_words::interface::TokenWords;
use crate::author::errors::FixedNamesError;
use crate::author::service::FixedVocabulary;
use crate::author::types::{ByteSlice, Bytes, CheckedNames, SourcePath};
use crate::connection::concepts::column_fill::interface::ColumnFill;
use crate::connection::concepts::fact_source::interface::FactSource;
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::file_visit::interface::{FileSources, ParsedVisit};
use crate::connection::concepts::file_visit::types::FileFacts;
use crate::connection::concepts::language_connection::interface::Connect;
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::token_source::interface::TokenSource;
use crate::connection::concepts::typed_reader::interface::RegisteredWalk;
use crate::connection::concepts::typed_reader::interface::{NumberedConsumer, TypedReader};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::SyntaxRenderer as _;
use crate::connection::service::{BoundVisit, WalkFactSource};
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, NoteRequest, ProjectUse, Recognition, RenderSupport,
    VisitRequest, WordRequest,
};
use crate::walk::interface::WalkUseCase;
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_symbols::FrozenDictionary;

/// Builds a single measurement count entry for `Instruments::leave`.
const fn count_metric(name: CountName, value: CountAmount) -> [MeasurementCount; 1] {
    [MeasurementCount { name, value }]
}
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Catalog, Description, Expansions, LanguageName, OptionalCapability, Provenance,
    Relation, RelationPromise, Symbol, UnknownName,
};
use ryo_symbols::Dictionary;
use ryo_table::{Count, NameText, Position};
use ryo_tree::{ElementForm, FileTree, KindBits, TokenText, TreeRead as _, TreeText as _};

/// Keep cleanup paired with every walk that passes the recognition gate.
struct WalkCleanup<'a, W: WalkUseCase> {
    /// The worker owns cleanup operations, including any provider-specific policy.
    walk: &'a W,
    /// Transient buffers lent to this visit.
    scratch: &'a mut W::Scratch,
}

impl<W: WalkUseCase> Drop for WalkCleanup<'_, W> {
    fn drop(&mut self) {
        self.walk.reset_after_file(self.scratch);
    }
}

/// Wraps a `WalkUseCase` and measuring kit as the `WalkEngine` the engine drives.
pub struct NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    /// Policies chosen together when this walk is registered.
    ports: NumberedPorts<C, R, T, F, B>,
    /// Underlying language walk implementation.
    pub(super) walk: W,
    /// Factory for per-worker dictionaries.
    pub(super) dictionaries: D,
    /// Static grammar field names captured once from the supplied vocabulary.
    pub(super) fields: FieldNames,
    /// Frozen base dictionary containing `""` at slot 0 followed by checked fixed names.
    pub(super) base: FrozenDictionary,
    /// Measuring adapter injected at link time.
    pub(super) instruments: I,
}

impl<W, I, D, C, R, T, F, B> fmt::Debug for NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

impl<W, I, D, C, R, T, F, B> FileSources<W> for NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    I: Instruments,
    C: Catalog + Send + Sync + 'static,
    R: Description + Send + Sync + 'static,
    T: TokenWords + 'static,
    F: ColumnFill + 'static,
    B: Connect<I, Linked = LanguageConnection<I>> + Clone + 'static,
{
    fn file_source<'a, 'f>(
        &'a self,
        file: &'a mut W::File<'f>,
    ) -> impl FactSource<Instruments = I> + 'a
    where
        'f: 'a,
    {
        WalkFactSource::<W, I, F>::new(&self.walk, &self.instruments, &self.ports.columns, file)
    }
    fn bind<'v>(
        &'v self,
        consumer: &'v mut impl FileVisit<Instruments = I>,
    ) -> impl ParsedVisit<W> + 'v {
        BoundVisit::new(self, consumer)
    }
}

impl<W, I, D, C, R, T, F, B> NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
    Self: WalkEngine<Instruments = I>,
{
    /// Wraps a language's `WalkUseCase` and measuring kit, validating and freezing its fixed names.
    ///
    /// The root supplies the same recorder to the walk, dictionary factory and this wrapper.
    /// The wrapper measures the vocabulary request and the walk measures its nested work.
    ///
    /// # Errors
    ///
    /// Returns `FixedNamesError::Empty` if any fixed name is empty, or `FixedNamesError::Twice`
    /// if a fixed name appears more than once in the fixed vocabulary.
    // ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor invoked by ryo_language::link!
    pub fn new(
        walk: W,
        dictionaries: D,
        instruments: I,
        ports: NumberedPorts<C, R, T, F, B>,
    ) -> Result<Self, FixedNamesError> {
        let vocab_start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));
        let WalkVocabulary { fields, fixed, .. } = walk.vocabulary();
        instruments.leave(vocab_start, &[]);

        let checked = CheckedNames::try_from(fixed.0.as_slice())?;

        let base = FixedVocabulary::new(&dictionaries, &instruments).freeze(checked);

        Ok(Self {
            ports,
            walk,
            dictionaries,
            fields,
            base,
            instruments,
        })
    }
}

impl<W, I, D, C, R, T, F, B> RegisteredWalk for NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
    C: Catalog + Send + Sync + 'static,
    R: Description + Send + Sync + 'static,
    T: TokenWords + 'static,
    F: ColumnFill + 'static,
    B: Connect<I, Linked = LanguageConnection<I>> + Clone + 'static,
{
    type Recorder = I;
    type Reader<'a>
        = TypedWalkReader<'a, W, I, Self>
    where
        Self: 'a;
    fn into_connection<P>(
        self,
        name: LanguageName,
        build: LanguageBuild,
        project: P,
    ) -> LanguageConnection<I>
    where
        P: ProjectEngine + 'static,
    {
        self.ports
            .connections
            .clone()
            .connect(name, build, self, project)
    }

    fn open_typed(&self) -> Self::Reader<'_> {
        let instruments = &self.instruments;
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = self.dictionaries.layer(&self.base);
        let named_words = self.dictionaries.layer(&self.base);
        instruments.leave(layer_start, &[]);
        instruments.leave(open_start, &[]);
        TypedWalkReader {
            walk: &self.walk,
            instruments: &self.instruments,
            fields: &self.fields,
            files: self,
            scratch: W::Scratch::default(),
            words: Vec::new(),
            fact_words,
            named_words,
            notes: Bytes::default(),
        }
    }
}

impl<W, I, D, C, R, T, F, B> WalkEngine for NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
    C: Catalog + Send + Sync + 'static,
    R: Description + Send + Sync + 'static,
    T: TokenWords + 'static,
    F: ColumnFill + 'static,
    B: Connect<I, Linked = LanguageConnection<I>> + Clone + 'static,
{
    type Instruments = I;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        let mut promised: Vec<OptionalCapability> = self
            .ports
            .catalog
            .all()
            .iter()
            .copied()
            .filter(|&relation| self.ports.description.provenance_of(relation) == Provenance::Trees)
            .filter(|&relation| {
                self.walk.coverage(relation) != Coverage::Absent(AbsenceCause::NotYetRead)
            })
            .filter_map(
                |relation| match self.ports.description.promise_of(relation) {
                    RelationPromise::Baseline => None,
                    RelationPromise::Optional(capability) => Some(capability),
                },
            )
            .collect();
        promised.extend_from_slice(self.walk.capabilities());
        promised
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.walk.configuration_identity()
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        self.walk.coverage(relation)
    }
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        self.walk.includes_expansions(relation)
    }
    fn kind_count(&self) -> Count {
        W::KIND_COUNT
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        self.walk.named_declarations()
    }
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
    fn open(&self) -> Box<dyn NumberedReader<Instruments = I> + '_> {
        Box::new(self.open_typed())
    }
    fn projections(&self) -> &'static [Relation] {
        PROJECTIONS
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.walk.recognizes(path)
    }
    fn render_support(&self) -> RenderSupport {
        W::Renderer::SUPPORT
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        self.walk.skips()
    }
    fn source_words(&self) -> SourceWords {
        self.walk.source_words()
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.walk.spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        self.walk.unknown_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        self.walk.uses_project()
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.walk.vocabulary()
    }
}

impl<W, I, D, C, R, T, F, B> TokenSource<I> for NumberedWalkService<W, I, D, C, R, T, F, B>
where
    W: WalkUseCase<Instruments = I>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
    C: Catalog + Send + Sync + 'static,
    R: Description + Send + Sync + 'static,
    T: TokenWords + 'static,
    F: ColumnFill + 'static,
    B: Connect<I, Linked = LanguageConnection<I>> + Clone + 'static,
{
    fn collect(
        &self,
        tree: &FileTree<I>,
        source: ByteSlice<'_>,
        symbols: &mut Symbols,
        words: &mut Vec<Symbol>,
    ) {
        let spellings = (0..usize::from(tree.element_count())).map(|index| {
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            token_spelling(tree, source, at, self.walk.spells(tree.kind_of(at)))
        });
        self.ports
            .tokens
            .collect_words(symbols, source, spellings, words);
    }
}

impl<S, I, C> FileVisit for Lend<'_, S, I, C>
where
    S: TokenSource<I>,
    I: Instruments,
    C: NumberedConsumer<Instruments = I>,
{
    type Instruments = I;
    fn visit<F>(&mut self, file: FileFacts<'_, I, F>)
    where
        F: FactSource<Instruments = I>,
    {
        self.visits = Count::from(usize::from(self.visits).saturating_add(1_usize));
        let visit_count = usize::from(self.visits);
        debug_assert!(visit_count == 1_usize, "walk must call visit at most once");
        if visit_count > 1_usize {
            return;
        }
        let FileFacts {
            tree,
            source,
            facts,
            ..
        } = file;
        let instruments = self.instruments;
        let completeness = facts.completeness();
        let count = usize::from(tree.element_count());
        self.elements = CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX));
        if self.words_request == WordRequest::Wanted {
            self.sources.collect(tree, source, self.symbols, self.words);
        } else {
            self.words.clear();
        }
        self.notes.as_mut_vec().clear();
        if self.notes_request == NoteRequest::Wanted {
            let notes_start = instruments.enter(PointName::from(LanguagePoint::Notes));
            facts.notes(tree, source, self.notes);
            let bytes = <&[u8]>::from(self.notes.as_slice()).len();
            let value = CountAmount::from(u64::try_from(bytes).unwrap_or(u64::MAX));
            instruments.leave(
                notes_start,
                &count_metric(CountName::from(LanguageCount::Bytes), value),
            );
        }

        let consume_start = instruments.enter(PointName::from(LanguagePoint::Consume));
        self.consume.consume(
            NumberedFile {
                tree,
                words: self.words,
                fact_words: self.fact_words,
                named_words: self.named_words,
                fields: self.fields,
                completeness,
                notes: self.notes,
                facts,
            },
            self.symbols,
        );
        instruments.leave(consume_start, &[]);
    }
}

impl<W, I, S> TypedReader for TypedWalkReader<'_, W, I, S>
where
    W: WalkUseCase<Instruments = I>,
    S: FileSources<W> + TokenSource<I>,
    I: Instruments,
{
    type Instruments = I;
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<I>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Instruments = I>,
    ) -> Result<(), WalkError> {
        let VisitRequest {
            request,
            naming,
            notes,
            words,
        } = visit;
        let instruments = self.instruments;
        let walk_point = PointName::from(LanguagePoint::Walk);
        let walk_start = instruments.enter(walk_point);

        if naming == LanguageNaming::Detected
            && self.walk.recognizes(request.path) != Recognition::Reads
        {
            instruments.outcome(walk_point, OutcomeName::from(LanguageOutcome::Unsupported));
            instruments.leave(walk_start, &[]);
            return Err(WalkError::Unsupported);
        }

        let clear_start = instruments.enter(PointName::from(LanguagePoint::WalkClear));
        ryo_symbols::intern::service::clear(&mut self.fact_words);
        ryo_symbols::intern::service::clear(&mut self.named_words);
        instruments.leave(clear_start, &[]);

        let writer_start = instruments.enter(PointName::from(LanguagePoint::WalkWriter));
        let mut writer = ryo_tree::tree_write::service::writer(tree, W::KIND_COUNT);
        instruments.leave(writer_start, &[]);

        let (outcome, elements, visits) = {
            let mut lend = Lend {
                sources: self.files,
                fields: self.fields,
                instruments: self.instruments,
                notes_request: notes,
                words_request: words,
                words: &mut self.words,
                fact_words: &mut self.fact_words,
                named_words: &mut self.named_words,
                notes: &mut self.notes,
                symbols,
                consume,
                elements: CountAmount::from(0_u64),
                visits: Count::from(0_usize),
            };
            let cleanup = WalkCleanup {
                walk: self.walk,
                scratch: &mut self.scratch,
            };
            let outcome = cleanup.walk.walk(
                request,
                &mut writer,
                cleanup.scratch,
                &mut self.files.bind(&mut lend),
            );
            (outcome, lend.elements, lend.visits)
        };

        shrink_reader_buffers(
            &mut self.words,
            &mut self.notes,
            &mut self.fact_words,
            &mut self.named_words,
        );

        let checked = match outcome {
            Ok(()) if usize::from(visits) == 0_usize => Err(WalkError::Unsupported),
            other => other,
        };
        match checked {
            Ok(()) => {
                instruments.outcome(walk_point, OutcomeName::from(LanguageOutcome::Walked));
                instruments.leave(
                    walk_start,
                    &count_metric(CountName::from(LanguageCount::Elements), elements),
                );
                Ok(())
            }
            Err(error) => {
                let verdict = match error {
                    WalkError::Library => OutcomeName::from(LanguageOutcome::Library),
                    WalkError::Unsupported => OutcomeName::from(LanguageOutcome::Unsupported),
                };
                instruments.outcome(walk_point, verdict);
                instruments.leave(walk_start, &[]);
                Err(error)
            }
        }
    }
}

impl<I: Instruments, C> NumberedConsumer for ClosureConsumer<'_, I, C>
where
    C: FnMut(NumberedFile<'_, I>, &mut Symbols) + ?Sized,
{
    type Instruments = I;
    fn consume<F>(&mut self, file: NumberedFile<'_, I, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = I>,
    {
        (self.consume)(
            NumberedFile {
                tree: file.tree,
                words: file.words,
                fact_words: file.fact_words,
                named_words: file.named_words,
                fields: file.fields,
                completeness: file.completeness,
                notes: file.notes,
                facts: file.facts,
            },
            symbols,
        );
    }
}

impl<W, I, S> NumberedReader for TypedWalkReader<'_, W, I, S>
where
    W: WalkUseCase<Instruments = I>,
    S: FileSources<W> + TokenSource<I>,
    I: Instruments,
{
    type Instruments = I;
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<I>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
        consume: &mut dyn FnMut(NumberedFile<'_, I>, &mut Symbols),
    ) -> Result<(), WalkError> {
        let mut adapter = ClosureConsumer {
            consume,
            worker: core::marker::PhantomData::<I>,
        };
        TypedReader::visit(self, visit, tree, symbols, &mut adapter)
    }
}

/// Clears per-visit reader buffers and shrinks oversized allocations back to soft caps.
fn shrink_reader_buffers(
    words: &mut Vec<Symbol>,
    notes: &mut Bytes,
    fact_words: &mut Dictionary<impl Instruments>,
    named_words: &mut Dictionary<impl Instruments>,
) {
    words.clear();
    if words.capacity() > TRIGGER_WORDS {
        words.shrink_to(RETAIN_WORDS);
    }
    let notes_vec = notes.as_mut_vec();
    notes_vec.clear();
    if notes_vec.capacity() > TRIGGER_NOTES_BYTES {
        notes_vec.shrink_to(RETAIN_NOTES_BYTES);
    }
    ryo_symbols::intern::service::clear(fact_words);
    ryo_symbols::intern::service::clear(named_words);
}

/// Borrows the decoded or as-written spelling of a text-bearing leaf.
fn token_spelling<'a>(
    tree: &'a FileTree<impl Instruments>,
    source: ByteSlice<'a>,
    at: Position,
    carriage: TextCarriage,
) -> SymbolText<'a> {
    if carriage == TextCarriage::Omitted
        || (tree.form_of(at) != ElementForm::Token && !tree.children_of(at).is_empty())
    {
        return SymbolText::NoBytes;
    }
    match tree.decoded_of(at) {
        TokenText::Decoded(decoded) => SymbolText::Text(decoded),
        TokenText::AsWritten => {
            let span = tree.span_of(at);
            let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
            <&[u8]>::from(source)
                .get(start..end)
                .map_or(SymbolText::NoBytes, |slice| {
                    match core::str::from_utf8(slice) {
                        Ok(valid) => SymbolText::Text(NameText::from(valid)),
                        Err(_) => SymbolText::NotUtf8,
                    }
                })
        }
    }
}
