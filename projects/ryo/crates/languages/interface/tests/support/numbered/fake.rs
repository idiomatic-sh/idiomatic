//! Captured numbered adapter for language interface replays.

use crate::language_capture::{FixtureEvent, FixtureFile};
use instrumentation::Instruments;
use ryo_language::connection::concepts::vocabulary::types::{FieldNames, WalkKinds};

use ryo_language::{
    AbsenceCause, ByteSpan, Bytes, Cells as _, CellsService, Connection as _, ConnectionService,
    Coverage, Demand, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FileCompleteness,
    FileId, FileTreeWriter, Fill, FillCompleteness, FillItem, Fillers, FixedNames, KindBits,
    NO_FIELD, NameText, Offset, Position, Relation, Rows, Symbol, SyntaxCompleteness, TextCarriage,
    TokenLink, TokenLinkRow, TreeImpact, TreeWrite as _, WalkVocabulary,
};
use ryo_symbols::Dictionary;

use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory,
};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    Expansions, FileFacts, FileRelation, FileVisit, OptionalCapability, ProjectUse, Recognition,
    SourcePath, SourceWords, UnknownName, WalkError, WalkRequest,
};
use ryo_table::Count;
use ryo_tree::tree_write;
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
struct BatchTokenLinkFill<I>(std::marker::PhantomData<fn() -> I>);

impl<I> FillItem for BatchTokenLinkFill<I>
where
    I: Instruments,
{
    type Walk = BatchWalk<I>;
    type Relation = TokenLink;

    fn fill(
        _instruments: &impl Instruments,
        file: &mut <Self::Walk as Fillers>::File<'_>,
        _words: &mut Dictionary<I>,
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

/// Creates workers sharing the immutable corpus and the replay recorder.
#[derive(Clone)]
pub(crate) struct BatchWalkFactory<I> {
    /// Corpus indexed once before opening any readers.
    files: Arc<HashMap<u32, FixtureFile>>,
    /// Recorder for this replay.
    instruments: I,
}

impl<I> BatchWalkFactory<I> {
    /// Retain the captured files for all workers.
    pub(crate) fn new(files: HashMap<u32, FixtureFile>, instruments: I) -> Self {
        Self {
            files: Arc::new(files),
            instruments,
        }
    }
}

impl<I: Instruments> ryo_language::WalkFactoryServicePort for BatchWalkFactory<I> {
    type Worker = BatchWalk<I>;

    fn worker(&self) -> Self::Worker {
        BatchWalk {
            files: Arc::clone(&self.files),
            instruments: self.instruments.clone(),
        }
    }
}

/// Multi-file `WalkUseCase` replaying real corpus tree events into `FileTreeWriter`.
pub(crate) struct BatchWalk<I> {
    /// Pre-indexed corpus file records keyed by file ordinal.
    files: Arc<HashMap<u32, FixtureFile>>,
    /// Measuring kit forwarded into `ConnectionService::file_source`.
    instruments: I,
}

impl<I: Instruments> Fillers for BatchWalk<I> {
    type Instruments = I;
    type File<'f> = WalkFileState<'f>;
    type Renderer = ryo_language::NoSyntaxRenderer;

    ryo_relations::each_relation!(walk_no_fillers_except_token_link);

    fn token_link(
        instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        ConnectionService.filled::<BatchTokenLinkFill<I>>(instruments, file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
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

    fn fills_are_complete(_file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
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
pub(crate) fn write_file_tree(
    writer: &mut FileTreeWriter<'_, impl Instruments>,
    events: &[FixtureEvent],
) {
    for event in events {
        match event {
            FixtureEvent::EnterNode { kind, start } => {
                writer.enter_node(KindBits::from(*kind), NO_FIELD, Offset::from(*start));
            }
            FixtureEvent::Token { kind, start, end } => {
                writer.token(
                    KindBits::from(*kind),
                    NO_FIELD,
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
                    NO_FIELD,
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
#[derive(Default)]
pub(crate) struct LayerObservation {
    /// Ordinary spellings in the fact layer in ID order.
    pub(crate) fact: Option<Vec<Vec<u8>>>,
    /// Ordinary spellings in the named layer in ID order.
    pub(crate) named: Option<Vec<Vec<u8>>>,
    /// Whether a write to one layer remained private.
    pub(crate) independent: bool,
}

/// Capture all ordinary slots only when both forward and reverse lookups agree.
fn ordinary_slots(words: &Dictionary<ryo_replay::ComponentKit>) -> Option<Vec<Vec<u8>>> {
    use ryo_symbols::{Lookup as _, TextId, TextLookup};
    (0..u64::from(words.count()))
        .map(|slot| {
            let id = TextId::from(u32::try_from(slot).ok()?);
            let text = words.text(id);
            (words.find(text) == TextLookup::Found(id)).then(|| <&[u8]>::from(text).to_vec())
        })
        .collect()
}

impl ryo_language::NumberedConsumer for LayerObservation {
    type Instruments = ryo_replay::ComponentKit;
    fn consume<F>(
        &mut self,
        file: ryo_language::NumberedFile<'_, ryo_replay::ComponentKit, F>,
        _symbols: &mut ryo_language::Symbols,
    ) where
        F: ryo_language::FactSource<Instruments = ryo_replay::ComponentKit>,
    {
        use ryo_symbols::{Intern as _, Lookup as _, TextBytes, TextLookup};
        self.fact = ordinary_slots(file.fact_words);
        self.named = ordinary_slots(file.named_words);
        let path = TextBytes::from(<&[u8]>::from(file.notes.as_slice()));
        let inserted = file.fact_words.intern(path);
        self.independent = file.fact_words.find(path) == TextLookup::Found(inserted)
            && file.named_words.find(path) == TextLookup::Missing;
    }
}

/// Wrap the stateless provider scratch so a missing reader reset fails on reuse.
#[derive(Default)]
pub(crate) struct BatchScratch {
    /// Present until the production reader returns this file's scratch.
    active: Option<()>,
}

impl ryo_language::WalkScratch for BatchScratch {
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
    type UseCase<'a, 'tree: 'a, V: FileVisit<Instruments = Self::Instruments> + 'a> =
        WalkUseCaseImpl<(
            &'a Self,
            &'a mut FileTreeWriter<'tree, Self::Instruments>,
            &'a mut Self::Scratch,
            &'a mut V,
        )>;

    type Scratch = BatchScratch;

    const KIND_COUNT: Count =
        ryo_table::table::service::count_from_le_bytes(512_usize.to_le_bytes());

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

impl<I: Instruments, V: FileVisit<Instruments = I>> WalkUseCase
    for WalkUseCaseImpl<(
        &BatchWalk<I>,
        &mut FileTreeWriter<'_, I>,
        &mut BatchScratch,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, scratch, visit) = &mut self.0;
        scratch.enter()?;
        let Some(record) = provider.files.get(&u32::from(request.file)) else {
            return Err(WalkError::Unsupported);
        };
        write_file_tree(tree, &record.events);
        let finished = tree_write::service::finished(tree);
        let mut state = WalkFileState {
            file: request.file,
            links: &record.links,
            note_bytes: record.path.as_bytes(),
        };
        let mut facts =
            ConnectionService.file_source::<BatchWalk<I>, I>(&mut state, &provider.instruments);
        visit.visit(FileFacts {
            tree: finished,
            source: request.source,
            facts: &mut facts,
            file: request.file,
            path: request.path,
        });
        Ok(())
    }
}
