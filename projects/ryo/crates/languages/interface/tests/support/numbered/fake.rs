//! Captured numbered adapter for language interface replays.
use crate::language_capture::{FixtureEvent, FixtureFile};
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{Bytes, FixedNames, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use ryo_language::connection::concepts::file_visit::types::ParsedFile;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fill_item::interface::FillItemServicePort as FillItem;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort;
use ryo_language::{CatalogService, CellsService};
use ryo_operators::prepare::types::Demand;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::{TokenLink, TokenLinkRow};
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ByteSpan, NameText, Offset, Position};
use ryo_table::table::types::{Count, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FieldCode, KindBits, TreeImpact,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Per-file state held during one `BatchWalk::walk` visit.
pub(crate) struct WalkFileState<'f> {
    /// File identifier for the open visit.
    pub(crate) file: FileId,
    /// Borrowed token-link pairs from the corpus fixture.
    pub(crate) links: &'f [(u32, u32)],
    /// Borrowed path bytes emitted as per-file project notes.
    pub(crate) note_bytes: &'f [u8],
}

/// Token-link filler for `BatchWalk<I>`.
struct BatchTokenLinkFill<'a, I>(&'a I);

impl<I> FillItem for BatchTokenLinkFill<'_, I>
where
    I: Instruments,
{
    type Instruments = I;
    type File<'f> = WalkFileState<'f>;
    type Relation = TokenLink;

    ryo_language::fills! {
        method BatchTokenLinkFill, self, kit = self.0;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<TokenLinkRow>,
        ) {
            for &(src, dst) in file.links {
                rows.write(TokenLinkRow {
                    source: CellsService.node_id(file.file, Position::from(src)),
                    target: CellsService.node_id(file.file, Position::from(dst)),
                    link_kind: Symbol::from(1_u32),
                    file: file.file,
                    span: ByteSpan {
                        start: Offset::from(src),
                        end: Offset::from(dst),
                    },
                });
            }
        }
    }
}

/// Generates absent filler bodies for every relation except `token_link`.
macro_rules! walk_no_filler_unless_token_link {
    (token_link $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => {
        ::ryo_language::no_filler!($module $($rest)*);
    };
}

/// Expands `walk_no_filler_unless_token_link` across the relation catalog.
macro_rules! walk_no_fillers_except_token_link {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(walk_no_filler_unless_token_link, $module); )* )*
    };
}

/// Creates workers sharing the immutable corpus.
#[derive(Clone)]
pub(crate) struct BatchWalkFactory<I> {
    /// Corpus indexed once before opening any readers.
    files: Arc<HashMap<u32, FixtureFile>>,
    /// Recorder selected for this worker.
    recorder: I,
}

impl<I> BatchWalkFactory<I> {
    /// Retain the captured files for all workers.
    pub(crate) fn new(recorder: I, files: HashMap<u32, FixtureFile>) -> Self {
        Self {
            files: Arc::new(files),
            recorder,
        }
    }
}

impl<I: Instruments> WalkFactoryServicePort for BatchWalkFactory<I> {
    type Worker = BatchWalk<I>;

    fn worker(&self) -> Self::Worker {
        BatchWalk {
            files: Arc::clone(&self.files),
            recorder: self.recorder.clone(),
        }
    }
}

/// Multi-file `WalkServicePort` replaying real corpus tree events into `FileTreeWriter`.
pub(crate) struct BatchWalk<I> {
    /// Pre-indexed corpus file records keyed by file ordinal.
    files: Arc<HashMap<u32, FixtureFile>>,
    /// Recorder selected for this worker.
    recorder: I,
}

impl<I: Instruments> Fillers for BatchWalk<I> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.recorder
    }
    type File<'f> = WalkFileState<'f>;
    type Renderer = NoSyntaxRenderer;

    ryo_relations::each_relation!(walk_no_fillers_except_token_link);

    fn token_link(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        FillDispatch::filled(
            &BatchTokenLinkFill(self.instruments()),
            file,
            words,
            demand,
            rows,
        )
    }

    fn completeness(&self,_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::TokenLink {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self,_file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|file, out| {
            let mut owned = core::mem::take(out);
            let mut vec = Vec::from(owned);
            vec.extend_from_slice(file.note_bytes);
            owned = Bytes::from(vec);
            *out = owned;
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if u16::from(kind) == 0_u16 {
            TextCarriage::Omitted
        } else {
            TextCarriage::Carries
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("root"),
                NameText::from("expr"),
                NameText::from("ident"),
            ]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from("token-link")]),
        }
    }
}

/// Writes one corpus file's preorder events into `writer`.
pub(crate) fn write_file_tree(writer: &mut impl TreeRead, events: &[FixtureEvent]) {
    for event in events {
        match event {
            FixtureEvent::EnterNode { kind, start } => {
                writer.enter_node(
                    KindBits::from(*kind),
                    FieldCode::NO_FIELD,
                    Offset::from(*start),
                );
            }
            FixtureEvent::Token { kind, start, end } => {
                writer.token(
                    KindBits::from(*kind),
                    FieldCode::NO_FIELD,
                    Offset::from(*start),
                    Offset::from(*end),
                );
            }
            FixtureEvent::DecodedToken {
                kind,
                start,
                end,
                decoded,
            } => {
                writer.decoded_token(
                    KindBits::from(*kind),
                    FieldCode::NO_FIELD,
                    Offset::from(*start),
                    Offset::from(*end),
                    NameText::from(decoded.as_str()),
                );
            }
            FixtureEvent::NodeProperty { .. } => {}
            FixtureEvent::LeaveNode { end } => {
                writer.leave_node(Offset::from(*end));
            }
            FixtureEvent::Diagnose {
                start,
                end,
                message,
            } => {
                writer.diagnose_with_metadata(
                    Offset::from(*start),
                    Offset::from(*end),
                    NameText::from(message.as_str()),
                    DiagnosticMetadata {
                        phase: DiagnosticPhase::Parse,
                        impact: TreeImpact::Incomplete,
                        code: DiagnosticCode::from("P001"),
                    },
                );
            }
        }
    }
}

/// Dictionary order and lookup behavior observed when a worker opens a captured file.
pub(crate) struct LayerObservation<D> {
    /// Operations chosen by this replay.
    pub(crate) dictionaries: D,
    /// Ordinary spellings in the fact layer in ID order.
    pub(crate) fact: Option<Vec<Vec<u8>>>,
    /// Ordinary spellings in the named layer in ID order.
    pub(crate) named: Option<Vec<Vec<u8>>>,
    /// Whether a write to one layer remained private.
    pub(crate) independent: bool,
}

/// Capture all ordinary slots only when both forward and reverse lookups agree.
impl<D: Dictionaries> LayerObservation<D> {
    /// Check a round trip through the spelling index for each assigned ID.
    fn ordinary_slots(&self, words: &Dictionary) -> Option<Vec<Vec<u8>>> {
        (0..u64::from(self.dictionaries.count(words)))
            .map(|slot| {
                let id = TextId::from(u32::try_from(slot).ok()?);
                let text = self.dictionaries.text(words, id);
                (self.dictionaries.find(words, text) == TextLookup::Found(id))
                    .then(|| <&[u8]>::from(text).to_vec())
            })
            .collect()
    }
}
impl<D: Dictionaries> NumberedConsumer for LayerObservation<D> {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.fact = self.ordinary_slots(file.fact_words);
        self.named = self.ordinary_slots(file.named_words);
        let path = TextBytes::from(file.notes.as_ref());
        let inserted = self.dictionaries.intern(file.fact_words, path);
        self.independent = self.dictionaries.find(file.fact_words, path)
            == TextLookup::Found(inserted)
            && self.dictionaries.find(file.named_words, path) == TextLookup::Missing;
    }
}

/// Wrap the stateless provider scratch so a missing reader reset fails on reuse.
#[derive(Default)]
pub(crate) struct BatchScratch {
    /// Present until the production reader returns this file's scratch.
    active: Option<()>,
}

impl WalkScratchServicePort for BatchScratch {
    fn reset_after_file(&mut self) {
        if let Some(mut scratch) = self.active.take() {
            scratch.reset_after_file();
        }
    }
}

impl BatchScratch {
    /// Reject a second file until the reader has released the previous one.
    pub(crate) fn enter(&mut self) -> Result<(), WalkError> {
        if self.active.replace(()).is_some() {
            return Err(WalkError::Library);
        }
        Ok(())
    }
}

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

impl<I: Instruments> WalkProviderServicePort for BatchWalk<I> {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = BatchScratch;

    const KIND_COUNT: Count = Count(512_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Reads
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<Tree: TreeRead, I: Instruments, V: ParsedVisitServicePort<BatchWalk<I>>> WalkServicePort
    for WalkUseCaseImpl<(&BatchWalk<I>, &mut Tree, &mut BatchScratch, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, scratch, visit) = &mut self.0;
        scratch.enter()?;
        let Some(record) = provider.files.get(&u32::from(request.file)) else {
            return Err(WalkError::Unsupported);
        };
        write_file_tree(*tree, &record.events);
        let finished = tree.finished().as_ref();
        let mut state = WalkFileState {
            file: request.file,
            links: &record.links,
            note_bytes: record.path.as_bytes(),
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Builds the 5-column shape matching `TokenLinkRow`.
pub(crate) fn token_link_shape() -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(Relation::TokenLink)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}
