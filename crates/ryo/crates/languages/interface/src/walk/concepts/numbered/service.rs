//! `NumberedWalk` constructor, `WalkEngine`, `TypedReader`, `NumberedReader`, and `token_word`.

use super::constants::{EMPTY_BYTES, PROJECTIONS};
use super::types::{ClosureConsumer, Lend, NumberedWalk, NumberedWalkState, TypedWalkReader};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::types::{ByteSlice, Bytes, CheckedNames, SourcePath};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::file_visit::types::FileFacts;
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{NumberedConsumer, TypedReader};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, NoteRequest, ProjectUse, Recognition, RelationNeeds,
    WalkRequest,
};
use crate::walk::interface::WalkUseCase;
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
    NO_SYMBOL, OptionalCapability, Provenance, Relation, RelationPromise, Symbol, UnknownName,
};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{Count, NameText, Position};
use ryo_tree::{ElementForm, FileTree, KindBits, TokenText, TreeRead as _, TreeText as _};

impl<W, I> NumberedWalk<W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    /// Wraps a language's `WalkUseCase` and measuring kit, validating and freezing its fixed names.
    ///
    /// # Errors
    ///
    /// Returns `FixedNamesError::Empty` if any fixed name is empty, or `FixedNamesError::Twice`
    /// if a fixed name appears more than once in `W::vocabulary().fixed`.
    pub fn new(walk: W, instruments: I) -> Result<Self, FixedNamesError> {
        let vocab_start = instruments.enter(PointName::from(LanguagePoint::Vocabulary));
        let WalkVocabulary { fields, fixed, .. } = W::vocabulary();
        instruments.leave(vocab_start, &[]);

        let checked = CheckedNames::try_from(fixed.0.as_slice())?;

        let freeze_start = instruments.enter(PointName::from(LanguagePoint::VocabularyFreeze));
        let mut base_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
        let _empty = base_words.intern(TextBytes::from(EMPTY_BYTES));
        for &name in checked.as_slice() {
            let text: &str = name.into();
            let _id = base_words.intern(TextBytes::from(text.as_bytes()));
        }
        let base = ryo_symbols::intern::service::freeze(base_words);
        instruments.leave(freeze_start, &[]);

        Ok(Self::from(NumberedWalkState {
            walk,
            fields,
            base,
            instruments,
        }))
    }

    /// Opens one per-worker typed reader retaining the concrete `Fillers::File` consumer path.
    #[must_use = "discarding the typed reader drops the opened worker state"]
    pub fn open_typed(&self) -> impl TypedReader + '_ {
        self.open_reader()
    }

    /// Allocates one worker reader with independent fact and named dictionary layers.
    fn open_reader(&self) -> TypedWalkReader<'_, W, I> {
        let state: &NumberedWalkState<W, I> = self.as_ref();
        let instruments = &state.instruments;
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = ryo_symbols::intern::service::layer(&state.base);
        let named_words = ryo_symbols::intern::service::layer(&state.base);
        instruments.leave(layer_start, &[]);
        instruments.leave(open_start, &[]);
        TypedWalkReader {
            walk: self,
            scratch: W::Scratch::default(),
            words: Vec::new(),
            fact_words,
            named_words,
            notes: Bytes::default(),
        }
    }
}

impl<W, I> WalkEngine for NumberedWalk<W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    fn capabilities(&self) -> Vec<OptionalCapability> {
        let mut promised: Vec<OptionalCapability> = CatalogService
            .all()
            .iter()
            .copied()
            .filter(|&relation| DescriptionService.provenance_of(relation) == Provenance::Trees)
            .filter(|&relation| W::coverage(relation) != Coverage::Absent(AbsenceCause::NotYetRead))
            .filter_map(|relation| match DescriptionService.promise_of(relation) {
                RelationPromise::Baseline => None,
                RelationPromise::Optional(capability) => Some(capability),
            })
            .collect();
        let state: &NumberedWalkState<W, I> = self.as_ref();
        promised.extend_from_slice(state.walk.capabilities());
        promised
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.as_ref().walk.configuration_identity()
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        W::coverage(relation)
    }
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        self.as_ref().walk.includes_expansions(relation)
    }
    fn kind_count(&self) -> Count {
        W::KIND_COUNT
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        self.as_ref().walk.named_declarations()
    }
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    fn open(&self) -> Box<dyn NumberedReader + '_> {
        Box::new(self.open_reader())
    }
    fn projections(&self) -> &'static [Relation] {
        PROJECTIONS
    }
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        self.as_ref().walk.recognizes(path, naming)
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        self.as_ref().walk.skips()
    }
    fn source_words(&self) -> SourceWords {
        self.as_ref().walk.source_words()
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        W::spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        self.as_ref().walk.unknown_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        self.as_ref().walk.uses_project()
    }
    fn vocabulary(&self) -> WalkVocabulary {
        W::vocabulary()
    }
}

impl<W, I, C> FileVisit for Lend<'_, W, I, C>
where
    W: WalkUseCase,
    I: Instruments,
    C: NumberedConsumer,
{
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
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
        let instruments = &self.walk.as_ref().instruments;
        let completeness = facts.completeness();
        let count = usize::from(tree.element_count());
        self.elements = CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX));
        self.words.clear();
        if self.needs.0.contains(&Relation::SyntaxTree) {
            let token_start = instruments.enter(PointName::from(LanguagePoint::TokenWords));
            self.words.reserve(count);
            for index in 0..count {
                let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                self.words.push(token_word(
                    tree,
                    source,
                    self.symbols,
                    at,
                    W::spells(tree.kind_of(at)),
                ));
            }
            let value = CountAmount::from(u64::try_from(self.words.len()).unwrap_or(u64::MAX));
            instruments.leave(
                token_start,
                &count_metric(CountName::from(LanguageCount::Elements), value),
            );
        }
        self.notes.as_mut_vec().clear();
        if self.request.notes == NoteRequest::Wanted {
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
                fields: &self.walk.as_ref().fields,
                completeness,
                notes: self.notes,
                facts,
            },
            self.symbols,
        );
        instruments.leave(consume_start, &[]);
    }
}

impl<W, I> TypedReader for TypedWalkReader<'_, W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    fn visit(
        &mut self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        _named: &[&FileRelation],
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        _project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        let instruments = &self.walk.as_ref().instruments;
        let walk_point = PointName::from(LanguagePoint::Walk);
        let walk_start = instruments.enter(walk_point);

        let clear_start = instruments.enter(PointName::from(LanguagePoint::WalkClear));
        ryo_symbols::intern::service::clear(&mut self.fact_words);
        ryo_symbols::intern::service::clear(&mut self.named_words);
        instruments.leave(clear_start, &[]);

        let writer_start = instruments.enter(PointName::from(LanguagePoint::WalkWriter));
        let mut writer = ryo_tree::tree_write::service::writer(tree, W::KIND_COUNT);
        instruments.leave(writer_start, &[]);

        let mut lend = Lend {
            walk: self.walk,
            request,
            needs,
            words: &mut self.words,
            fact_words: &mut self.fact_words,
            named_words: &mut self.named_words,
            notes: &mut self.notes,
            symbols,
            consume,
            elements: CountAmount::from(0_u64),
            visits: Count::from(0_usize),
        };
        let walk = &self.walk.as_ref().walk;
        let outcome = walk.walk(request, needs, &mut writer, &mut self.scratch, &mut lend);
        let checked = match outcome {
            Ok(()) if usize::from(lend.visits) == 0_usize => Err(WalkError::Unsupported),
            other => other,
        };
        match checked {
            Ok(()) => {
                instruments.outcome(walk_point, OutcomeName::from(LanguageOutcome::Walked));
                instruments.leave(
                    walk_start,
                    &count_metric(CountName::from(LanguageCount::Elements), lend.elements),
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
                Err(WalkError::Unsupported)
            }
        }
    }
}

impl NumberedConsumer for ClosureConsumer<'_> {
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, symbols: &mut Symbols)
    where
        F: FactSource,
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

impl<W, I> NumberedReader for TypedWalkReader<'_, W, I>
where
    W: WalkUseCase,
    I: Instruments,
{
    fn visit(
        &mut self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        named: &[&FileRelation],
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols),
    ) -> Result<(), WalkError> {
        let mut adapter = ClosureConsumer(consume);
        TypedReader::visit(
            self,
            request,
            needs,
            named,
            project,
            tree,
            symbols,
            &mut adapter,
        )
    }
}

/// Extracts and interns the text of a leaf element whose kind carries text, else `NO_SYMBOL`.
pub(super) fn token_word(
    tree: &FileTree,
    source: ByteSlice<'_>,
    symbols: &mut Symbols,
    at: Position,
    carriage: TextCarriage,
) -> Symbol {
    if carriage == TextCarriage::Omitted
        || (tree.form_of(at) != ElementForm::Token && !tree.children_of(at).is_empty())
    {
        return NO_SYMBOL;
    }
    let text = match tree.decoded_of(at) {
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
    };
    text.map_or(NO_SYMBOL, |spelling| {
        SymbolTableService.intern_derived(symbols, source, spelling)
    })
}
