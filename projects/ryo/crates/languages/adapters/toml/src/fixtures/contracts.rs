//! Composition for TOML unit tests.
use crate::domain::documents::{
    interface::Documents,
    types::{Header, Keyness},
};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::{
    service::FileViewService,
    types::{DecodedSlice, Decodings, TomlFile, TomlScratch, TomlSyntax, WrittenSlice},
};
use crate::domain::syntax::interface::{Syntax, Values, Vocabulary};
use crate::domain::syntax::types::{Field, Kind};
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    ByteSpan, Dictionary, EntryObservation, FilePath, NameText, NodeId, ObservedEntries,
    ObservedEntryState, Offset, Position, ProjectContext, Symbol,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// The provider's parser and readers, bound to the fixture kit.
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkUseCase<Instruments = QuietKit, Scratch = TomlScratch> {
    crate::build_walk(QuietKit)
}

/// The production file reader for tests of individual components.
pub(crate) const fn view() -> FileViewService<QuietKit, ryo_language::CellsService> {
    FileViewService::new(QuietKit, ryo_language::CellsService)
}

/// The same grammar used to build the fixture trees.
pub(crate) const fn grammar() -> crate::domain::syntax::service::SyntaxService<QuietKit> {
    crate::domain::syntax::service::SyntaxService::new(QuietKit)
}

/// Bind the production parser to the same fixture kit as the file reader.
pub(crate) fn parser() -> impl crate::outbound::syntax::interface::SyntaxPort<QuietKit> {
    crate::outbound::syntax::composition::build_parser(QuietKit, view(), grammar())
}

/// Count calls through a selected reader while preserving its production behavior.
pub(crate) struct CountedReader<R> {
    /// Production reader under observation.
    pub(crate) reader: R,
    /// Calls to the operation under observation.
    pub(crate) calls: Arc<AtomicUsize>,
}

/// Count each traversal of a document.
impl<R: Documents> Documents for CountedReader<R> {
    fn keyness(&self, kind: Kind) -> Keyness {
        self.reader.keyness(kind)
    }

    fn visit_document<D>(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        root: Position,
        document: &mut D,
        open: impl FnMut(&mut D, Header) -> Option<Position>,
        pair: impl FnMut(&mut D, Position, Position),
    ) {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.reader.visit_document(tree, root, document, open, pair);
    }
}

/// Count each observed-entry receipt requested by project resolution.
impl<R: ProjectContext> ProjectContext for CountedReader<R> {
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation] {
        self.reader.entries(entries)
    }
    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation> {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.reader.receipt(entries)
    }
    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        self.reader.state(entries, path)
    }
}

/// Count the decoded tokens the parser records.
impl<R: FileView> FileView for CountedReader<R> {
    type Instruments = R::Instruments;
    fn kind(&self, syntax: &TomlSyntax<'_, impl ryo_language::Instruments>, at: Position) -> Kind {
        self.reader.kind(syntax, at)
    }
    fn children<'f, K>(
        &self,
        syntax: &TomlSyntax<'f, K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, K, R>
    where
        K: ryo_language::Instruments,
    {
        self.reader.children(syntax, at)
    }
    fn parent(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        self.reader.parent(syntax, at)
    }
    fn between<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> WrittenSlice<'f> {
        self.reader.between(syntax, start, end)
    }
    fn written<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> WrittenSlice<'f> {
        self.reader.written(syntax, at)
    }
    fn decoded<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<DecodedSlice<'f>> {
        self.reader.decoded(syntax, at)
    }
    fn span_at(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        self.reader.span_at(syntax, at)
    }
    fn node_cell(
        &self,
        syntax: &TomlSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.reader.node_cell(syntax, at)
    }
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        self.reader.word(words, text)
    }
    fn key_text<'a>(
        &self,
        tree: &TomlSyntax<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> crate::domain::key_slots::types::KeyText<'a> {
        self.reader.key_text(tree, at)
    }
    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedSlice<'_>,
    ) {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.reader.record(decodings, start, end, text);
    }
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, Self::Instruments>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut TomlScratch,
    ) -> TomlFile<'f, Self::Instruments> {
        self.reader.open(writer, request, scratch)
    }
}

/// Observe the grammar used by the provider's writer, vocabulary and readers.
#[derive(Clone)]
pub(crate) struct ObservedGrammar<R> {
    /// Production grammar for the underlying file.
    pub(crate) reader: R,
    /// Number of value edges written.
    pub(crate) roles: Arc<AtomicUsize>,
    /// Number of value classifications during relation reads.
    pub(crate) values: Arc<AtomicUsize>,
}

/// Count the value edges assigned by the numbered tree writer.
impl<R: Syntax> Syntax for ObservedGrammar<R> {
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        // Reverse all four codes so even the root reveals use of production defaults.
        let code = match field {
            Field::SimpleKey => 0_u16,
            Field::Val => 1_u16,
            Field::Key => 2_u16,
            Field::None => 3_u16,
        };
        ryo_language::field_code_from_le_bytes(code.to_le_bytes())
    }
    fn field_between(&self, parent: Kind, element: Kind) -> Field {
        let field = self.reader.field_between(parent, element);
        if field == Field::Val {
            let _previous = self.roles.fetch_add(1, Ordering::Relaxed);
        }
        field
    }
}

/// Observe the value classifications performed on the finished tree.
impl<R: Values> Values for ObservedGrammar<R> {
    fn value_kind(&self, kind: Kind) -> Option<ryo_language::ValueKind> {
        let _previous = self.values.fetch_add(1, Ordering::Relaxed);
        self.reader.value_kind(kind)
    }
}

/// Supply a distinctive name for the role used by the fixture values.
impl<R: Vocabulary> Vocabulary for ObservedGrammar<R> {
    fn names(&self) -> ryo_language::WalkKinds {
        self.reader.names()
    }
    fn fields(&self) -> impl Iterator<Item = Field> {
        [Field::SimpleKey, Field::Val, Field::Key, Field::None].into_iter()
    }
    fn field_name(&self, field: Field) -> NameText<'static> {
        if field == Field::Val {
            NameText::from("selected-value")
        } else {
            self.reader.field_name(field)
        }
    }
}
