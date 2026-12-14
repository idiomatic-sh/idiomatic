//! `NumberedWalk` constructor, `WalkEngine`, `TypedReader`, `NumberedReader`, and `token_spelling`.

use super::constants::{
    PROJECTIONS, RETAIN_NOTES_BYTES, RETAIN_WORDS, TRIGGER_NOTES_BYTES, TRIGGER_WORDS,
};
use super::interface::{LanguageRegistration, RegistrationServicePort};
use super::types::{ClosureConsumer, NumberedWalk, OrdinaryRegistration, TypedWalkReader};
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::service::FixedVocabulary;
use crate::author::types::{ByteSlice, Bytes, CheckedNames, SourcePath};
use crate::connection::concepts::file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::file_visit::types::ParsedFile;
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::language_connection::service::ConnectionBuilder;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{NumberedConsumer, TypedReader};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::{FactSource, Fillers, SyntaxRenderer as _};
use crate::connection::service::ProviderFactSource;
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, NoteRequest, ProjectUse, Recognition, RenderSupport,
    VisitRequest, WordRequest,
};
use crate::walk::interface::{
    WalkFactoryServicePort, WalkProviderServicePort, WalkScratch as _, WalkUseCase as _,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};

/// Builds a single measurement count entry for `Instruments::leave`.
const fn count_metric(name: CountName, value: CountAmount) -> [MeasurementCount; 1] {
    [MeasurementCount { name, value }]
}
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Catalog as _, CatalogService, Description as _, DescriptionService, Expansions,
    LanguageName, OptionalCapability, Provenance, Relation, RelationPromise, Symbol, UnknownName,
};
use ryo_symbols::Dictionary;
use ryo_table::{Count, NameText, Position};
use ryo_tree::{ElementForm, FileTree, KindBits, TokenText, TreeRead as _, TreeText as _};

impl<F, T> WalkFactoryServicePort for F
where
    F: Fn() -> T + Send + Sync + 'static,
    T: WalkProviderServicePort,
{
    type Worker = T;

    fn worker(&self) -> Self::Worker {
        self()
    }
}

/// One checked walk and its matching project, waiting to be linked.
#[derive(Debug)]
pub struct RegistrationService<W, I, D, P>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
{
    /// Name supplied by the provider.
    name: LanguageName,
    /// Version of the provider that built the walk.
    build: LanguageBuild,
    /// Validated vocabulary and worker dependencies.
    walk: NumberedWalk<W, I, D>,
    /// Project engine from the same provider.
    project: P,
}

impl<I: Instruments> LanguageRegistration<I> for OrdinaryRegistration {
    type Registered = LanguageConnection<I>;
    type Pending<'a, W, P, D>
        = RegistrationService<W, I, D, P>
    where
        Self: 'a,
        W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_symbols::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<W, I, D, P>
    From<(
        &mut OrdinaryRegistration,
        LanguageName,
        LanguageBuild,
        NumberedWalk<W, I, D>,
        P,
    )> for RegistrationService<W, I, D, P>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
{
    fn from(
        (_, name, build, walk, project): (
            &mut OrdinaryRegistration,
            LanguageName,
            LanguageBuild,
            NumberedWalk<W, I, D>,
            P,
        ),
    ) -> Self {
        Self {
            name,
            build,
            walk,
            project,
        }
    }
}

impl<W, I, D, P> RegistrationServicePort for RegistrationService<W, I, D, P>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageConnection<I>;

    fn register(self) -> Self::Registered {
        ConnectionBuilder::new(self.walk.instruments.clone()).connect(
            self.name,
            self.build,
            self.walk,
            self.project,
        )
    }
}

impl<W, I, D> NumberedWalk<W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
{
    /// Wraps a language's `WalkProviderServicePort` and measuring kit, validating and freezing its fixed names.
    ///
    /// The root supplies the same recorder to the walk, dictionary factory and this wrapper.
    /// The wrapper measures the vocabulary request and the walk measures its nested work.
    ///
    /// # Errors
    ///
    /// Returns `FixedNamesError::Empty` if any fixed name is empty, or `FixedNamesError::Twice`
    /// if a fixed name appears more than once in the fixed vocabulary.
    // ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor invoked by ryo_language::link!
    pub fn new(workers: W, dictionaries: D, instruments: I) -> Result<Self, FixedNamesError> {
        let vocab_start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));
        let walk = workers.worker();
        let vocabulary = walk.vocabulary();
        instruments.leave(vocab_start, &[]);

        let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())?;

        let base = FixedVocabulary::new(&dictionaries, &instruments).freeze(checked);

        Ok(Self {
            workers,
            walk,
            dictionaries,
            vocabulary,
            base,
            instruments,
        })
    }

    /// Construct a reader's language worker against the registered grammar.
    ///
    /// # Errors
    ///
    /// A factory that changes the grammar or parser configuration after
    /// registration cannot safely reuse the frozen dictionary or cached facts.
    pub fn try_worker(&self) -> Result<W::Worker, WalkError> {
        let worker = self.workers.worker();
        if worker.configuration_identity() != self.walk.configuration_identity()
            || worker.vocabulary() != self.vocabulary
        {
            return Err(WalkError::WorkerMismatch);
        }
        Ok(worker)
    }

    /// Opens one per-worker typed reader retaining the concrete `Fillers::File` consumer path.
    #[must_use = "discarding the typed reader drops the opened worker state"]
    pub fn open_typed(&self) -> TypedWalkReader<'_, W, I, D> {
        let instruments = &self.instruments;
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = self.dictionaries.layer(&self.base);
        let named_words = self.dictionaries.layer(&self.base);
        instruments.leave(layer_start, &[]);
        let reader = TypedWalkReader {
            walk: self,
            worker: self.try_worker(),
            scratch: <W::Worker as WalkProviderServicePort>::Scratch::default(),
            words: Vec::new(),
            fact_words,
            named_words,
            notes: Bytes::default(),
        };
        instruments.leave(open_start, &[]);
        reader
    }
}

impl<W, I, D> WalkEngine for NumberedWalk<W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
{
    type Instruments = I;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        let mut promised: Vec<OptionalCapability> = CatalogService
            .all()
            .iter()
            .copied()
            .filter(|&relation| DescriptionService.provenance_of(relation) == Provenance::Trees)
            .filter(|&relation| {
                self.walk.coverage(relation) != Coverage::Absent(AbsenceCause::NotYetRead)
            })
            .filter_map(|relation| match DescriptionService.promise_of(relation) {
                RelationPromise::Baseline => None,
                RelationPromise::Optional(capability) => Some(capability),
            })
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
        W::Worker::KIND_COUNT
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
        <W::Worker as Fillers>::Renderer::SUPPORT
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

/// Bridges `ParsedVisitServicePort::visit` from `WalkUseCase::walk` to `NumberedConsumer::consume`.
struct NumberedVisitService<'a, W, I, D, C>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Owning numbered walk carrying field names and instruments.
    walk: &'a NumberedWalk<W, I, D>,
    /// Whether per-file project notes are requested for this visit.
    notes_request: NoteRequest,
    /// Whether per-element token words are requested for this visit.
    words_request: WordRequest,
    /// Reusable token-word slice populated when `WordRequest::Wanted` is requested.
    words: &'a mut Vec<Symbol>,
    /// Per-file dictionary for catalog fills and renders.
    fact_words: &'a mut Dictionary<I>,
    /// Independent per-file dictionary for named relations.
    named_words: &'a mut Dictionary<I>,
    /// Reusable per-file notes buffer.
    notes: &'a mut Bytes,
    /// Per-file symbol arena lent by the caller.
    symbols: &'a mut Symbols,
    /// Downstream typed consumer receiving the numbered file.
    consume: &'a mut C,
    /// Element count recorded for `language.walk` measurement.
    elements: CountAmount,
    /// Number of times `ParsedVisitServicePort::visit` was invoked during this walk.
    visits: Count,
}

impl<W, I, D, C> ParsedVisitServicePort<W::Worker> for NumberedVisitService<'_, W, I, D, C>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
    C: NumberedConsumer<Instruments = I>,
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, I, &mut <W::Worker as Fillers>::File<'file>>)
    where
        W::Worker: 'file,
    {
        self.visits = Count::from(usize::from(self.visits).saturating_add(1_usize));
        let visit_count = usize::from(self.visits);
        debug_assert!(visit_count == 1_usize, "walk must call visit at most once");
        if visit_count > 1_usize {
            return;
        }
        let ParsedFile {
            tree,
            request,
            model,
        } = file;
        let source = request.source;
        let instruments = &self.walk.instruments;
        let mut facts = ProviderFactSource::<W::Worker, I>::new(model, instruments);
        let completeness = facts.completeness();
        let count = usize::from(tree.element_count());
        self.elements = CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX));
        if self.words_request == WordRequest::Wanted {
            let spellings = (0..count).map(|index| {
                let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                token_spelling(tree, source, at, self.walk.walk.spells(tree.kind_of(at)))
            });
            TokenWordsService::new(instruments).collect_words(
                self.symbols,
                source,
                spellings,
                self.words,
            );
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
                fields: &self.walk.vocabulary.fields,
                completeness,
                notes: self.notes,
                facts: &mut facts,
            },
            self.symbols,
        );
        instruments.leave(consume_start, &[]);
    }
}

impl<W, I, D> TypedReader for TypedWalkReader<'_, W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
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
        let instruments = &self.walk.instruments;
        let walk_point = PointName::from(LanguagePoint::Walk);
        let walk_start = instruments.enter(walk_point);

        let walk = match &self.worker {
            Ok(worker) => worker,
            Err(error) => {
                instruments.outcome(
                    walk_point,
                    OutcomeName::from(LanguageOutcome::WorkerMismatch),
                );
                instruments.leave(walk_start, &[]);
                return Err(*error);
            }
        };
        // Registration owns routing. Use the same classifier that selected this language.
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
        let mut writer = ryo_tree::tree_write::service::writer(tree, W::Worker::KIND_COUNT);
        instruments.leave(writer_start, &[]);

        let (outcome, elements, visits) = {
            let mut lend = NumberedVisitService {
                walk: self.walk,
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
            let outcome =
                crate::walk::factory::new(walk, &mut writer, &mut self.scratch, &mut lend)
                    .walk(request);
            (outcome, lend.elements, lend.visits)
        };

        self.scratch.reset_after_file();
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
                    WalkError::WorkerMismatch => OutcomeName::from(LanguageOutcome::WorkerMismatch),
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

impl<I: Instruments> NumberedConsumer for ClosureConsumer<'_, I> {
    type Instruments = I;
    fn consume<F>(&mut self, file: NumberedFile<'_, I, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = I>,
    {
        (self.0)(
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

impl<W, I, D> NumberedReader for TypedWalkReader<'_, W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_symbols::Dictionaries<Instruments = I>,
    I: Instruments,
{
    type Instruments = I;
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<I>,
        symbols: &mut Symbols,
        consume: &mut dyn FnMut(NumberedFile<'_, I>, &mut Symbols),
    ) -> Result<(), WalkError> {
        let mut adapter = ClosureConsumer(consume);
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
pub(super) fn token_spelling<'a>(
    tree: &'a FileTree<impl Instruments>,
    source: ByteSlice<'a>,
    at: Position,
    carriage: TextCarriage,
) -> Option<NameText<'a>> {
    if carriage == TextCarriage::Omitted
        || (tree.form_of(at) != ElementForm::Token && !tree.children_of(at).is_empty())
    {
        return None;
    }
    match tree.decoded_of(at) {
        TokenText::Decoded(decoded) => Some(decoded),
        TokenText::AsWritten => {
            let span = tree.span_of(at);
            let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
            <&[u8]>::from(source).get(start..end).and_then(|slice| {
                match core::str::from_utf8(slice) {
                    Ok(valid) => Some(NameText::from(valid)),
                    Err(_) => None,
                }
            })
        }
    }
}
