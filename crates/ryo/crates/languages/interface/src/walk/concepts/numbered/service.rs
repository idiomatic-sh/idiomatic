//! `NumberedWalk` constructor, `WalkEngine`, `TypedReader`, `NumberedReader`, and `token_word`.

use super::constants::{
    COUNT_BYTES, COUNT_ELEMENTS, EMPTY_BYTES, OUTCOME_LIBRARY, OUTCOME_UNSUPPORTED, OUTCOME_WALKED,
    PROJECTIONS,
};
use super::types::{
    ClosureConsumer, Lend, NumberedWalk, TypedWalkReader, base_ref, fields_ref, instruments_ref,
    make_numbered, walk_ref,
};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::types::{ByteSlice, Bytes, CheckedNames, SourcePath};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::file_visit::types::FileFacts;
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::points::types::LanguagePoint;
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
use instrumentation::{CountAmount, Instruments, MeasurementCount, PointName};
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

        Ok(make_numbered(walk, fields, base, instruments))
    }

    /// Opens one per-worker typed reader retaining the concrete `Fillers::File` consumer path.
    #[must_use = "discarding the typed reader drops the opened worker state"]
    pub fn open_typed(&self) -> impl TypedReader + '_ {
        self.open_reader()
    }

    /// Allocates one worker reader with independent fact and named dictionary layers.
    fn open_reader(&self) -> TypedWalkReader<'_, W, I> {
        let instruments = instruments_ref(self);
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = ryo_symbols::intern::service::layer(base_ref(self));
        let named_words = ryo_symbols::intern::service::layer(base_ref(self));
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
        promised.extend_from_slice(walk_ref(self).capabilities());
        promised
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        walk_ref(self).configuration_identity()
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        W::coverage(relation)
    }
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        walk_ref(self).includes_expansions(relation)
    }
    fn kind_count(&self) -> Count {
        W::KIND_COUNT
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        walk_ref(self).named_declarations()
    }
    fn open(&self) -> Box<dyn NumberedReader + '_> {
        Box::new(self.open_reader())
    }
    fn projections(&self) -> &'static [Relation] {
        PROJECTIONS
    }
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        walk_ref(self).recognizes(path, naming)
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        walk_ref(self).skips()
    }
    fn source_words(&self) -> SourceWords {
        walk_ref(self).source_words()
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        W::spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        walk_ref(self).unknown_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        walk_ref(self).uses_project()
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
        let instruments = instruments_ref(self.walk);
        let completeness = facts.completeness();
        let count = usize::from(tree.element_count());
        self.elements = CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX));
        self.words.clear();
        if self.needs.0.contains(&Relation::SyntaxTree) {
            let token_start = instruments.enter(PointName::from(LanguagePoint::TokenWords));
            self.words.reserve(count);
            for index in 0..count {
                let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                let kind = tree.kind_of(at);
                self.words
                    .push(token_word::<W>(tree, source, self.symbols, at, kind));
            }
            let word_count = CountAmount::from(u64::try_from(self.words.len()).unwrap_or(u64::MAX));
            instruments.leave(
                token_start,
                &[MeasurementCount {
                    name: COUNT_ELEMENTS,
                    value: word_count,
                }],
            );
        }
        self.notes.as_mut_vec().clear();
        if self.request.notes == NoteRequest::Wanted {
            let notes_start = instruments.enter(PointName::from(LanguagePoint::Notes));
            facts.notes(tree, source, self.notes);
            let bytes = <&[u8]>::from(self.notes.as_slice()).len();
            let byte_count = CountAmount::from(u64::try_from(bytes).unwrap_or(u64::MAX));
            instruments.leave(
                notes_start,
                &[MeasurementCount {
                    name: COUNT_BYTES,
                    value: byte_count,
                }],
            );
        }

        let consume_start = instruments.enter(PointName::from(LanguagePoint::Consume));
        self.consume.consume(
            NumberedFile {
                tree,
                words: self.words,
                fact_words: self.fact_words,
                named_words: self.named_words,
                fields: fields_ref(self.walk),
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
        _project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        let instruments = instruments_ref(self.walk);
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
        let outcome =
            walk_ref(self.walk).walk(request, needs, &mut writer, &mut self.scratch, &mut lend);
        let checked = match outcome {
            Ok(()) if usize::from(lend.visits) == 0_usize => Err(WalkError::Unsupported),
            other => other,
        };
        match checked {
            Ok(()) => {
                instruments.outcome(walk_point, OUTCOME_WALKED);
                let count = MeasurementCount {
                    name: COUNT_ELEMENTS,
                    value: lend.elements,
                };
                instruments.leave(walk_start, &[count]);
                Ok(())
            }
            Err(error) => {
                let verdict = match error {
                    WalkError::Library => OUTCOME_LIBRARY,
                    WalkError::Unsupported => OUTCOME_UNSUPPORTED,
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
        project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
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
pub(super) fn token_word<W>(
    tree: &FileTree,
    source: ByteSlice<'_>,
    symbols: &mut Symbols,
    at: Position,
    kind: KindBits,
) -> Symbol
where
    W: WalkUseCase,
{
    if W::spells(kind) == TextCarriage::Omitted {
        return NO_SYMBOL;
    }
    let is_leaf = tree.form_of(at) == ElementForm::Token || tree.children_of(at).is_empty();
    if !is_leaf {
        return NO_SYMBOL;
    }
    let text = match tree.decoded_of(at) {
        TokenText::Decoded(decoded) => Some(decoded),
        TokenText::AsWritten => {
            let span = tree.span_of(at);
            let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
            let Some(slice) = <&[u8]>::from(source).get(start..end) else {
                return NO_SYMBOL;
            };
            let Ok(valid) = core::str::from_utf8(slice) else {
                return NO_SYMBOL;
            };
            Some(NameText::from(valid))
        }
    };
    text.map_or(NO_SYMBOL, |spelling| {
        SymbolTableService.intern_derived(symbols, source, spelling)
    })
}
