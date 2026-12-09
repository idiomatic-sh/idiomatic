//! Replay and synthetic growth workloads for `walk`.

use super::author::{
    FixtureEvent, FixtureFile, LanguageFixture, check_operation_count, decode_capture,
};
use crate::store_table::{PreparedShape, Store, open_worker};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds,
};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, ByteSpan, Bytes, Catalog as _, Cells as _, CellsService, ColumnNumber,
    ColumnSet, Connection as _, ConnectionService, Coverage, Demand, DiagnosticCode,
    DiagnosticMetadata, DiagnosticPhase, Expansions, FactAnswer, FactSource, FieldRequest,
    FileCompleteness, FileFacts, FileId, FilePath, FileProject, FileRelation, FileRows, FileTree,
    FileTreeWriter, FileVisit, Fill, FillCompleteness, FillItem, Fillers, FixedNames, KindBits,
    LanguageNaming, NO_FIELD, NO_SYMBOL, NameText, NamedRequest, NoteRequest, NumberedConsumer,
    NumberedFile, NumberedWalk, ObservedEntries, ObservedEntryState, Offset, OptionalCapability,
    Position, ProjectSearchScope, ProjectUse, Recognition, Relation, RelationNeeds, RenderOutcome,
    RenderRequest, Rows, SourcePath, SourceWords, Symbol, Symbols, SyntaxCompleteness, TableFill,
    TextCarriage, TokenLink, TokenLinkRow, TreeImpact, TreeRead as _, TreeWrite as _,
    TypedReader as _, UnknownName, VisitRequest, WalkEngine as _, WalkError, WalkRequest,
    WalkVocabulary,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::Dictionary;
use ryo_table::{Count, Shape, StoredRead as _, Tables as _};
use ryo_tree::tree_write;
use std::collections::HashMap;
use std::hint::black_box;
use std::path::Path;

/// Empty `FileProject` passed to `TypedReader::visit`.
struct EmptyProject(ProjectSearchScope);

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

/// Per-file state held during one `BatchWalk::walk` visit.
struct WalkFileState<'f> {
    /// File identifier for the open visit.
    file: FileId,
    /// Borrowed token-link pairs from the corpus fixture.
    links: &'f [(u32, u32)],
    /// Borrowed path bytes emitted as per-file project notes.
    note_bytes: &'f [u8],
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
        file: &mut <Self::Walk as Fillers>::File<'_>,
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

/// Multi-file `WalkUseCase` replaying real corpus tree events into `FileTreeWriter`.
struct BatchWalk<I> {
    /// Pre-indexed corpus file records keyed by file ordinal.
    files: HashMap<u32, FixtureFile>,
    /// Measuring kit forwarded into `ConnectionService::file_source`.
    instruments: I,
}

impl<I: Instruments> Fillers for BatchWalk<I> {
    type File<'f> = WalkFileState<'f>;

    ryo_relations::each_relation!(walk_no_fillers_except_token_link);

    fn token_link(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        ConnectionService.filled::<BatchTokenLinkFill<I>>(file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::TokenLink {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, _bytes: ByteSlice<'_>, out: &mut Bytes) {
        let mut owned = core::mem::take(out);
        let mut vec = Vec::from(owned);
        vec.extend_from_slice(file.note_bytes);
        owned = Bytes::from(vec);
        *out = owned;
    }

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        if u16::from(kind) == 0_u16 {
            TextCarriage::Omitted
        } else {
            TextCarriage::Carries
        }
    }

    fn vocabulary() -> WalkVocabulary {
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
fn write_file_tree(writer: &mut FileTreeWriter<'_>, events: &[FixtureEvent]) {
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

impl<I: Instruments> WalkUseCase for BatchWalk<I> {
    type Scratch = ();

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

    fn recognizes(&self, _path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let Some(record) = self.files.get(&u32::from(request.file)) else {
            return Err(WalkError::Unsupported);
        };
        write_file_tree(tree, &record.events);
        let finished = tree_write::service::finished(tree);
        let mut state = WalkFileState {
            file: request.file,
            links: &record.links,
            note_bytes: record.path.as_bytes(),
        };
        let mut facts = ConnectionService.file_source::<Self, I>(&mut state, &self.instruments);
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

/// Builds the 5-column shape matching `TokenLinkRow`.
fn token_link_shape() -> Shape {
    let cols: Vec<ryo_table::ShapeColumn> = ryo_language::CatalogService
        .columns(Relation::TokenLink)
        .iter()
        .map(|&column| ryo_table::ShapeColumn {
            name: <&str>::from(ryo_language::CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: ryo_language::CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// `NumberedConsumer` filling `Relation::TokenLink` into a local pooled mock `TableFill`.
struct StoreWalkConsumer<'s> {
    /// Pooled worker store accepting filled columns.
    store: &'s mut Store<Off>,
    /// Prepared 5-column `token-link` shape.
    shape: &'s PreparedShape,
    /// Demand passed to `FactSource::fill`.
    demand: &'s Demand,
    /// Accumulated totals across the batch.
    observed: WalkObserved,
}

impl NumberedConsumer for StoreWalkConsumer<'_> {
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, _symbols: &mut Symbols)
    where
        F: FactSource,
    {
        self.observed.files = self.observed.files.saturating_add(1_u64);
        let elems = u64::try_from(usize::from(file.tree.element_count())).unwrap_or(u64::MAX);
        self.observed.elements = self.observed.elements.saturating_add(elems);
        let non_empty = file.words.iter().filter(|&&word| word != NO_SYMBOL).count();
        self.observed.token_words = self
            .observed
            .token_words
            .saturating_add(u64::try_from(non_empty).unwrap_or(u64::MAX));

        let mut sink = self.store.write_filled(self.shape);
        let answer = file
            .facts
            .fill(Relation::TokenLink, self.demand, file.fact_words, &mut sink);
        if matches!(answer, FactAnswer::Answered(_))
            && let Ok(slot) = self.store.filled(sink)
        {
            let table = self.store.bound(&slot);
            let rows =
                u64::try_from(usize::from(self.store.read(&table).rows())).unwrap_or(u64::MAX);
            self.observed.filled_rows = self.observed.filled_rows.saturating_add(rows);
        }
    }
}

/// Observed totals from one `WalkReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WalkObserved {
    /// Files walked in the batch.
    files: u64,
    /// Total `FileTree` elements built across all files.
    elements: u64,
    /// Total non-`NO_SYMBOL` token words interned by `NumberedWalk`.
    token_words: u64,
    /// Total `token-link` rows filled into the local pooled table mock during single-parse visits.
    filled_rows: u64,
    /// Whether `walk.projections()` reports the expected native tree projections.
    projections_ok: bool,
}

/// Prepared state for one `WalkReplay` iteration.
pub(crate) struct WalkPrepared<I>
where
    I: Instruments,
{
    /// Constructed `NumberedWalk` bound to the replay's measuring kit.
    walk: NumberedWalk<BatchWalk<I>, I>,
    /// Multi-file batch descriptors (`path`, `source`).
    inputs: Vec<(String, Vec<u8>)>,
}

/// Replay `WalkUseCase` + `NumberedWalk` single-parse visits across all four corpora.
pub(crate) struct WalkReplay;

impl<I: Instruments> ReplayCase<I> for WalkReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.visit_batch");
    type Prepared = WalkPrepared<I>;
    type Expected = WalkObserved;
    type Output<'a> = WalkObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: LanguageFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
        let (files, elements, token_words, filled_rows) = fixture.expected.walk();
        let expected = WalkObserved {
            files,
            elements,
            token_words,
            filled_rows,
            projections_ok: true,
        };
        let mut files_map = HashMap::with_capacity(fixture.files.len());
        let mut inputs = Vec::with_capacity(fixture.files.len());
        for (idx, file) in fixture.files.into_iter().enumerate() {
            let ordinal = u32::try_from(idx).unwrap_or(u32::MAX);
            inputs.push((file.path.clone(), file.source.clone()));
            let _prev = files_map.insert(ordinal, file);
        }
        let walk = NumberedWalk::new(
            BatchWalk {
                files: files_map,
                instruments: kit.clone(),
            },
            kit,
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: WalkPrepared { walk, inputs },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let walk = &state.walk;
        let projections_ok =
            walk.projections() == [Relation::SemanticSyntax, Relation::SemanticChild];
        let inputs = &state.inputs;
        let mut observed = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let mut store = open_worker(Off);
                    let shape = store.prepare(&token_link_shape());
                    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
                    let needs = RelationNeeds(&[Relation::SyntaxTree, Relation::TokenLink]);
                    let project = EmptyProject(ProjectSearchScope::Undeclared);
                    let mut reader = walk.open_typed();
                    let mut tree = FileTree::default();
                    let mut symbols = Symbols::default();
                    let mut consumer = StoreWalkConsumer {
                        store: &mut store,
                        shape: &shape,
                        demand: &demand,
                        observed: WalkObserved::default(),
                    };

                    for (idx, (path, source)) in inputs.iter().enumerate() {
                        let request = WalkRequest {
                            path: SourcePath::from(path.as_str()),
                            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                            source: ByteSlice::from(source.as_slice()),
                            naming: LanguageNaming::Detected,
                            notes: NoteRequest::Wanted,
                            fields: FieldRequest::Unwanted,
                        };
                        let _visited = reader.visit(
                            VisitRequest {
                                request,
                                needs,
                                named: &[],
                                project: &project,
                            },
                            &mut tree,
                            &mut symbols,
                            &mut consumer,
                        );
                    }
                    consumer.observed
                })
                .join()
                .unwrap_or_default()
        });
        observed.projections_ok = projections_ok;
        observed
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "files-walked",
            (actual.files == expected.files)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk files mismatch: expected {}, observed {}",
                        expected.files, actual.files
                    ))
                }),
        );
        checks.check(
            "elements",
            (actual.elements == expected.elements)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk elements mismatch: expected {}, observed {}",
                        expected.elements, actual.elements
                    ))
                }),
        );
        checks.check(
            "token-words",
            (actual.token_words == expected.token_words)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk token_words mismatch: expected {}, observed {}",
                        expected.token_words, actual.token_words
                    ))
                }),
        );
        checks.check(
            "filled-rows",
            (actual.filled_rows == expected.filled_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk filled_rows mismatch: expected {}, observed {}",
                        expected.filled_rows, actual.filled_rows
                    ))
                }),
        );
        checks.check(
            "projections",
            (actual.projections_ok == expected.projections_ok)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk projections mismatch: expected {}, observed {}",
                        expected.projections_ok, actual.projections_ok
                    ))
                }),
        );
    }
}

/// Builds a synthetic `FixtureFile` for Divan growth batch visits.
fn synthetic_walk_file(idx: u32) -> FixtureFile {
    let source = b"fn alpha(beta, gamma) { return delta }".to_vec();
    let events = vec![
        FixtureEvent::EnterNode {
            kind: 0_u16,
            start: 0_u32,
        },
        FixtureEvent::EnterNode {
            kind: 1_u16,
            start: 0_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 3_u32,
            end: 8_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 9_u32,
            end: 13_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 15_u32,
            end: 20_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 31_u32,
            end: 36_u32,
        },
        FixtureEvent::LeaveNode { end: 38_u32 },
        FixtureEvent::LeaveNode { end: 38_u32 },
    ];
    FixtureFile {
        path: format!("src/mod_{idx:04}.py"),
        source,
        events,
        targets: Vec::new(),
        floats: Vec::new(),
        links: vec![(2_u32, 3_u32), (3_u32, 4_u32), (4_u32, 5_u32)],
    }
}

/// Divan growth workload timing `NumberedWalk` single-parse visits across `count` files
/// into reused `FileTree`, `Symbols`, and local pooled mock `TableFill`.
pub(crate) fn visit_batch(bencher: Bencher<'_, '_>, count: u32) {
    let file_count = usize::try_from(count).unwrap_or(usize::MAX);
    let mut files_map = HashMap::with_capacity(file_count);
    let mut inputs = Vec::with_capacity(file_count);
    for idx in 0_u32..count {
        let file = synthetic_walk_file(idx);
        inputs.push((file.path.clone(), file.source.clone()));
        let _prev = files_map.insert(idx, file);
    }
    let Ok(walk) = NumberedWalk::new(
        BatchWalk {
            files: files_map,
            instruments: Off,
        },
        Off,
    ) else {
        return;
    };
    let mut store = open_worker(Off);
    let shape = store.prepare(&token_link_shape());
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let needs = RelationNeeds(&[Relation::SyntaxTree, Relation::TokenLink]);
    let project = EmptyProject(ProjectSearchScope::Undeclared);
    let mut boxed_reader = walk.open();
    if let Some((first_path, first_source)) = inputs.first() {
        let mut probe_tree = FileTree::default();
        let mut probe_symbols = Symbols::default();
        let mut visited_elements = 0_usize;
        let probe_req = WalkRequest {
            path: SourcePath::from(first_path.as_str()),
            file: FileId::from(0_u32),
            source: ByteSlice::from(first_source.as_slice()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            fields: FieldRequest::Unwanted,
        };
        let visit_res = boxed_reader.visit(
            VisitRequest {
                request: probe_req,
                needs,
                named: &[],
                project: &project,
            },
            &mut probe_tree,
            &mut probe_symbols,
            &mut |file, _symbols| {
                visited_elements = usize::from(file.tree.element_count());
            },
        );
        assert_eq!(
            visit_res,
            Ok(()),
            "erased NumberedReader visits first synthetic file cleanly"
        );
        assert_eq!(
            visited_elements, 6_usize,
            "erased NumberedReader populates all six synthetic tree elements"
        );
    }
    let mut reader = walk.open_typed();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();

    bencher.bench_local(|| {
        let mut consumer = StoreWalkConsumer {
            store: &mut store,
            shape: &shape,
            demand: &demand,
            observed: WalkObserved::default(),
        };
        for (idx, (path, source)) in inputs.iter().enumerate() {
            let request = WalkRequest {
                path: SourcePath::from(path.as_str()),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                source: ByteSlice::from(source.as_slice()),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                fields: FieldRequest::Unwanted,
            };
            let _visited = reader.visit(
                VisitRequest {
                    request,
                    needs,
                    named: &[],
                    project: &project,
                },
                &mut tree,
                &mut symbols,
                &mut consumer,
            );
        }
        let _observed = black_box(consumer.observed);
    });
}
