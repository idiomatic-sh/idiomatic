//! Test fixtures for the `walk` use case: fake ports and silent instruments.

use super::use_case::{EmbeddedReaders, WalkPorts};
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax::types::Stretch;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::{SyntaxReading, WriteNumbers};
use crate::domain::syntax_reading::types::{NameMark, WordSink};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::outbound::syntax::fixtures::fake::SyntaxFake;
use ryo_language::{
    ByteSlice, Instruments, MeasurementCount, OutcomeName, PointName, Recognition, SourcePath,
};
use ryo_language::{
    Dictionary, KindBits, NameText, Offset, ParameterKind, Position, PropertyId, Symbol,
};

/// Silent `Instruments` implementation for `walk` unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkQuietInstruments;

impl Instruments for WalkQuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Embedded readers double that claims no embedded markup format.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EmptyEmbeddedReaders;

impl EmbeddedReaders for EmptyEmbeddedReaders {
    fn claims(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn stretches<'a>(
        &self,
        _path: SourcePath<'_>,
        _source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>> {
        None
    }
}

/// Builds a `TypeScriptWalk` wired with `SyntaxFake`, `EmptyEmbeddedReaders`, and `NotesFake`.
#[must_use = "constructs a fake-backed walk use case for unit tests"]
pub(crate) fn fake_walk()
-> impl ryo_language::walk::interface::WalkUseCase<Instruments = WalkQuietInstruments> {
    TypeScriptWalk {
        ports: WalkPorts {
            grammar: crate::domain::syntax::service::SyntaxService::new(WalkQuietInstruments),
            carriers: crate::domain::patterns::types::CarrierReader {
                trees: ryo_language::TreesService,
            },
            fields: crate::domain::fields::service::FieldsService::new(WalkQuietInstruments),
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                WalkQuietInstruments,
                crate::relation_readers(
                    WalkQuietInstruments,
                    crate::fixtures::name_facts(WalkQuietInstruments),
                    crate::fixtures::syntax(WalkQuietInstruments),
                    FileViewService::new(WalkQuietInstruments, ryo_language::CellsService),
                    crate::domain::model::service::ModelService::new(
                        WalkQuietInstruments,
                        ryo_language::KeysService,
                    ),
                    ryo_language::KeysService,
                ),
            ),
            scripts: super::service::ScriptSelectionService::new(
                WalkQuietInstruments,
                crate::domain::language::service::LanguageService::new(WalkQuietInstruments),
                EmptyEmbeddedReaders,
            ),
            views: FileViewService::new(WalkQuietInstruments, ryo_language::CellsService),
            model: crate::domain::model::service::ModelService::new(
                WalkQuietInstruments,
                ryo_language::KeysService,
            ),
            syntax: SyntaxFake,
            notes: WalkNotes {
                facts: FactNotesService::new(
                    WalkQuietInstruments,
                    crate::fixtures::name_facts(WalkQuietInstruments),
                    crate::fixtures::syntax(WalkQuietInstruments),
                ),
                codec: NotesFake,
            },
            instruments: WalkQuietInstruments,
        },
    }
}

/// Keep token children visible to name decoding while hiding AST child nodes.
#[derive(Clone)]
pub(crate) struct TokenChildrenOnly<I> {
    instruments: I,
    syntax: crate::domain::syntax_reading::service::SyntaxReadingService<
        I,
        FileViewService<I, ryo_language::CellsService>,
        ryo_language::DecodedService,
    >,
}

impl<I: Instruments> TokenChildrenOnly<I> {
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            instruments: instruments.clone(),
            syntax: crate::fixtures::syntax(instruments),
        }
    }
}

impl<I: Instruments> SyntaxReading for TokenChildrenOnly<I> {
    type Numbers = TracedNumbers<
        I,
        FileViewService<I, ryo_language::CellsService>,
        ryo_language::DecodedService,
    >;

    fn into_numbers(self) -> Self::Numbers {
        TracedNumbers {
            inner: self.syntax.into_numbers(),
            instruments: self.instruments,
        }
    }

    fn word_sink<'w, K>(
        &self,
        words: &'w mut Dictionary<K>,
        built: &'w mut WordBuffer,
    ) -> WordSink<'w, K>
    where
        K: Instruments,
    {
        self.syntax.word_sink(words, built)
    }

    fn kind_bits(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> KindBits {
        self.syntax.kind_bits(file, at)
    }

    fn kind(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Kind {
        self.syntax.kind(file, at)
    }

    fn is_token(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Leaf {
        self.syntax.is_token(file, at)
    }

    fn parent(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Position {
        self.syntax.parent(file, at)
    }

    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let reader = &self.syntax;
        reader
            .children(file, at)
            .filter(move |child| !matches!(reader.kind(file, *child), Kind::Node(_)))
    }

    fn start_of(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Offset {
        self.syntax.start_of(file, at)
    }

    fn end_of(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Offset {
        self.syntax.end_of(file, at)
    }

    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> Option<NameText<'a>> {
        self.syntax.decoded_of(file, at)
    }

    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
        property: PropertyId,
    ) -> Option<NameText<'a>> {
        self.syntax.property_of(file, at, property)
    }

    fn last(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Position {
        self.syntax.last(file, at)
    }

    fn positions<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
    ) -> impl Iterator<Item = Position> + 'a {
        self.syntax.positions(file)
    }

    fn written<'a>(
        &self,
        file: &TypeScriptFile<'a, impl Instruments>,
        at: Position,
    ) -> NameText<'a> {
        self.syntax.written(file, at)
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut WordSink<'_, impl Instruments>,
        at: Position,
    ) -> Symbol {
        self.syntax.spelling(file, words, at)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut WordSink<'_, impl Instruments>,
        at: Position,
    ) -> Symbol {
        self.syntax.kind_symbol(file, words, at)
    }

    fn parameter_kind(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> ParameterKind {
        self.syntax.parameter_kind(file, at)
    }

    fn derived(&self, words: &mut WordSink<'_, impl Instruments>, text: NameText<'_>) -> Symbol {
        self.syntax.derived(words, text)
    }

    fn text_of<'a>(
        &self,
        words: &'a WordSink<'_, impl Instruments>,
        symbol: Symbol,
    ) -> Option<NameText<'a>> {
        self.syntax.text_of(words, symbol)
    }

    fn begin_name(&self, words: &mut WordSink<'_, impl Instruments>) -> NameMark {
        self.syntax.begin_name(words)
    }

    fn push_text(&self, words: &mut WordSink<'_, impl Instruments>, text: NameText<'_>) {
        self.syntax.push_text(words, text);
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_, impl Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.syntax.push_span(words, source, start, end);
    }

    fn push_name(&self, words: &mut WordSink<'_, impl Instruments>, symbol: Symbol) {
        self.syntax.push_name(words, symbol);
    }

    fn end_name(&self, words: &mut WordSink<'_, impl Instruments>, from: NameMark) -> Symbol {
        self.syntax.end_name(words, from)
    }
}

/// Records exactness checks made through the substituted syntax reader.
pub(crate) struct TracedNumbers<I, V, D> {
    /// Selected recording worker.
    instruments: I,
    /// Standard numeric projection for the rest of the contract.
    inner: crate::domain::syntax_reading::types::NumericWriter<I, V, D>,
}

impl<I: Instruments, V: crate::domain::file_view::interface::FileView, D: ryo_language::Decoded>
    WriteNumbers for TracedNumbers<I, V, D>
{
    fn exactness_of(
        &self,
        kind: NameText<'_>,
        value: NameText<'_>,
        raw: NameText<'_>,
    ) -> ryo_language::Flag {
        let start = self
            .instruments
            .enter(PointName::from("TracedNumbers.exactness_of"));
        let exact = self.inner.exactness_of(kind, value, raw);
        self.instruments.leave(start, &[]);
        exact
    }

    fn numeric_literal_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    ) {
        self.inner.numeric_literal_rows(file, words, rows);
    }
}
