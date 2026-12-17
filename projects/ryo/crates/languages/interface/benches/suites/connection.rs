//! Replay and synthetic growth workloads for `connection`.
use crate::connection_fake::{
    ConnFileState, ConnProject, ConnWalk, FileMetadata, MANIFEST_NAMES, NAMED_SCHEMA,
    STATIC_FIXED_NAMES, SyntaxErrorCounter,
};
use crate::language_capture::LanguageFixture;
use crate::{connection_fake, language_capture, store_table};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::token_words;
use ryo_language::author::concepts::token_words::types::TokenSpelling;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, FixedWord, GivenProjectInventory, ObservedEntries,
    PrimaryFileRole, ProjectSearchScope, Repository, RootPath, SourcePath, SyntaxCompleteness,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::declared::types::WantedMatch;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FactsServicePort, FileFactsServicePort, NamedFillServicePort,
    WorkerFactsServicePort,
};
use ryo_language::connection::concepts::file_visit;
use ryo_language::connection::concepts::file_visit::interface::FileVisitServicePort;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fixed::interface::FixedServicePort;
use ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort as KeyedFillDispatch;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectToRead,
};
use ryo_language::connection::concepts::languages::interface::LanguagesServicePort;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::{
    ManifestFile, ManifestText, PerFileSupport,
};
use ryo_language::connection::concepts::project_rows::interface::ProjectRowsServicePort;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, WalkVocabulary,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::{
    facts, fixed, language_port, languages, manifest, project_rows, vocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::interface::ConnectionServicePort;
use ryo_language::connection::types::LanguageBuild;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::{
    Coverage, FactAnswer, FileCompleteness, FileRows, Fill, FillCompleteness, NamedRequest,
    ProjectUse, Recognition,
};
use ryo_language::link;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort as _;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::prepare::types::{ColumnSet, Demand};
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::{AnalyzedSourceRow, TokenLinkRow};
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::{DiagnosticRows as FileDiagnostics, KindBits, TokenText};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::hint;

/// Generates absent filler bodies for every relation except `token_link`.
macro_rules! conn_no_filler_unless_token_link {
    (token_link $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => {
        ::ryo_language::no_filler!($module $($rest)*);
    };
}

/// Expands `conn_no_filler_unless_token_link` across the full relation catalog.
macro_rules! conn_no_fillers_except_token_link {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(conn_no_filler_unless_token_link, $module); )* )*
    };
}

impl<I: Instruments, D: Dictionaries> Fillers for ConnWalk<I, D> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0.instruments
    }
    type File<'f> = ConnFileState;
    type Renderer = Self;

    ryo_relations::each_relation!(conn_no_fillers_except_token_link);

    fn token_link(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        KeyedFillDispatch::filled_keyed(
            &mut ryo_language::fills!(@bind &self.0,rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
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

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            let mut replies = Vec::with_capacity(request.relations.len());
            let file_word = CellWord::from(u64::from(u32::from(file.file)));
            for (schema, sink) in request.relations.iter().zip(out.iter_mut()) {
                let label_word = worker.1.intern(
                    request.words,
                    TextBytes::from(<&str>::from(schema.name).as_bytes()),
                );
                let label_cell = CellWord::from(u64::from(u32::from(label_word)));
                for column in schema.columns {
                    let mut cells = sink.take();
                    cells.clear();
                    cells.reserve(file.named_rows);
                    for row_idx in 0_usize..file.named_rows {
                        let cell = match column.kind {
                            CellKind::Symbol => label_cell,
                            CellKind::File => file_word,
                            CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag => {
                                CellWord::from(u64::try_from(row_idx).unwrap_or(u64::MAX))
                            }
                        };
                        cells.push(cell);
                    }
                    sink.column(cells);
                }
                replies.push(Ok(FileRows::Complete));
            }
            replies
        })
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Carries
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

/// Prepared state for one `ConnectionReplay` iteration.
pub(crate) struct ConnectionPrepared<I: Instruments, D, T, A> {
    trees: T,
    diagnostics: A,
    worker: ConnWalk<I, D>,
    fixture: LanguageFixture,
    kit: I,
}

/// Observed totals from one `ConnectionReplay` run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ConnectionObserved {
    /// Analyzed source file identifiers returned by the linked project.
    project_rows: ProjectFileRows,
    /// Total whole-relation `token-link` rows filled into the local pooled table mock.
    filled_rows: u64,
    /// Total keyed `token-link` rows filled via `Demand::Key`.
    keyed_rows: u64,
    /// Total named-relation rows filled into the local pooled table mock.
    named_rows: u64,
    /// Total `syntax-error` rows emitted by `ConnectionService::syntax_error_rows`.
    syntax_errors: u64,
    /// Total `RenderOutcome::Rendered` replies observed.
    rendered: u64,
    /// Number of linked languages exposed by `LanguagePort`.
    linked_count: u64,
    /// The port and reader still expose the declared behavior.
    declarations_match: bool,
    /// Fixed-word roundtrip checks passed.
    fixed_checked: u64,
}

/// Replay `ConnectionService`, `FactSource`, `fills!`, `link!`, and `LanguagePort` across all four corpora.
pub(crate) struct ConnectionReplay;

impl<
    I: Instruments,
    D: Dictionaries<Instruments = I>,
    T: FileTrees,
    A: DiagnosticsServicePort + Send + Sync + 'static,
> ReplayCase<I, (I, D, T, A)> for ConnectionReplay
{
    const OPERATION: OperationId = OperationId::new("language.connection.fill_and_read");
    type Prepared = ConnectionPrepared<I, D, T, A>;
    type Expected = ConnectionObserved;
    type Output<'a> = ConnectionObserved;

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees, diagnostics): (I, D, T, A),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = language_capture::decode_capture(capture)?;
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<I, (I, D, T, A)>>::OPERATION,
            fixture.files.len(),
        )?;
        let (filled_rows, keyed_rows, named_rows, syntax_errors, rendered) =
            fixture.expected.connection();
        let mut project_rows = ProjectFileRows::default();
        for index in 0_usize..fixture.files.len() {
            let id = u32::try_from(index)
                .map_err(|error| ReplayError::new(format!("file index overflow {error}")))?;
            Rows::write(
                &mut project_rows,
                AnalyzedSourceRow {
                    path: FileId::from(id),
                },
            );
        }
        let expected = ConnectionObserved {
            project_rows,
            filled_rows,
            keyed_rows,
            named_rows,
            syntax_errors,
            rendered,
            linked_count: 1_u64,
            declarations_match: true,
            fixed_checked: u64::try_from(fixture.fixed_names.len().min(STATIC_FIXED_NAMES.len()))
                .unwrap_or(u64::MAX),
        };
        Ok(Preparation {
            prepared: ConnectionPrepared {
                trees,
                fixture,
                diagnostics,
                worker: ConnWalk::new(kit.clone(), dictionaries),
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        std::thread::scope(|scope| {
            scope
                .spawn(move || state.run_connection_batch())
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (name, reference, observed) in [
            ("filled-rows", expected.filled_rows, actual.filled_rows),
            ("keyed-rows", expected.keyed_rows, actual.keyed_rows),
            ("named-rows", expected.named_rows, actual.named_rows),
            (
                "syntax-errors",
                expected.syntax_errors,
                actual.syntax_errors,
            ),
            ("rendered", expected.rendered, actual.rendered),
        ] {
            checks.check(
                name,
                (observed == reference).then_some(()).ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection {name} mismatch: expected {reference}, observed {observed}"
                    ))
                }),
            );
        }
        checks.check(
            "project-rows",
            (actual.project_rows == expected.project_rows)
                .then_some(())
                .ok_or_else(|| ReplayError::new("analyzed source rows differ from fixture files")),
        );
        checks.check(
            "linked-count",
            (actual.linked_count == expected.linked_count)
                .then_some(())
                .ok_or_else(|| ReplayError::new("linked language count mismatch")),
        );
        checks.check(
            "linked-declarations",
            (actual.declarations_match == expected.declarations_match)
                .then_some(())
                .ok_or_else(|| ReplayError::new("linked declarations differ")),
        );
        checks.check(
            "fixed-words",
            (actual.fixed_checked == expected.fixed_checked)
                .then_some(())
                .ok_or_else(|| ReplayError::new("fixed word check count mismatch")),
        );
    }
}

/// Verifies `ConnectionService::fixed` across the first `count` static fixed names.
fn check_fixed_names(count: usize) -> u64 {
    let facts = facts::factory::new(cells::factory::new(Off), Off);
    let fixed_len = count.min(STATIC_FIXED_NAMES.len());
    let fixed_refs: Vec<NameText<'static>> = STATIC_FIXED_NAMES
        .iter()
        .take(fixed_len)
        .map(|&name| {
            let span = ByteSpan {
                start: Offset::from(0u32),
                end: Offset::from(u32::try_from(name.len()).expect("fixed name length")),
            };
            let spelling =
                facts.spelling(TokenText::AsWritten, ByteSlice::from(name.as_bytes()), span);
            assert_eq!(spelling, TokenSpelling::Text(NameText::from(name)));
            NameText::from(name)
        })
        .collect();
    let fixed_names = FixedNames(fixed_refs);
    let mut fixed_checked = 0_u64;
    for idx in 0_usize..fixed_len {
        let place = u32::try_from(idx).unwrap_or(u32::MAX);
        let text_id = fixed::factory::new(Off).fixed(&fixed_names, FixedWord::from(place));
        if u32::from(text_id) == place.saturating_add(1_u32) {
            fixed_checked = fixed_checked.saturating_add(1_u64);
        }
    }
    fixed_checked
}

impl<I: Instruments, D: Dictionaries<Instruments = I>, T: FileTrees, A: DiagnosticsServicePort>
    ConnectionPrepared<I, D, T, A>
{
    /// Runs the full connection workload on a fresh worker thread with local pooled mock tables.
    fn run_connection_batch(&self) -> ConnectionObserved {
        let fixture = &self.fixture;
        let dictionaries = &self.worker.1;
        let mut store = store_table::open_worker(Off);
        let link_shape = store.prepare(&connection_fake::token_link_shape());
        let named_prepared = store.prepare(&connection_fake::named_shape());

        let mut observed = ConnectionObserved {
            fixed_checked: check_fixed_names(fixture.fixed_names.len()),
            ..ConnectionObserved::default()
        };

        let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
        let context = RenderContext::from("expr".to_owned());
        let mut words = dictionaries.layer(&FrozenDictionary::default());
        let mut named_words = dictionaries.layer(&FrozenDictionary::default());
        let mut symbols = Symbols::default();
        let mut diag_counter = SyntaxErrorCounter::default();
        let delivery =
            file_visit::factory::new(facts::factory::new(cells::factory::new(Off), Off), Off);

        for (idx, file) in fixture.files.iter().enumerate() {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let tree = connection_fake::build_diagnostic_tree(
                &self.trees,
                &file.events,
                fixture.vocab_kinds,
            );
            for row in self.diagnostics.syntax_error_rows(
                FileDiagnostics::from(tree.as_ref()),
                file_id,
                &mut words,
            ) {
                diag_counter.write(row);
            }

            let mut state = ConnFileState {
                file: file_id,
                links: file.links.clone(),
                named_rows: file.links.len(),
            };

            let encoder = cells::factory::new(Off);
            let policy = facts::factory::new(encoder.clone(), self.worker.instruments().clone());
            let provider = connection_fake::bind_facts(&policy, &self.worker);
            let mut source = provider.open(&mut state);
            let syntax = FileFactsServicePort::completeness(&source).syntax;
            assert_eq!(syntax, SyntaxCompleteness::Complete);
            let complete = FileFactsServicePort::fills_are_complete(&source);
            assert_eq!(complete, FillCompleteness::Complete);
            let mut notes = Bytes::default();
            FileFactsServicePort::notes(
                &mut source,
                tree.as_ref(),
                ByteSlice::from(&b""[..]),
                &mut notes,
            );
            let mut delivered = 0usize;
            ConsumeServicePort::consume(
                FileMetadata(&source, &mut delivered),
                NumberedFile {
                    tree: tree.as_ref(),
                    words: &[],
                    fact_words: &mut words,
                    named_words: &mut named_words,
                    fields: &FieldNames::default(),
                    completeness: source.completeness(),
                    notes: &notes,
                },
                &mut symbols,
            );

            delivery
                .validate(Count::from(delivered))
                .expect("one metadata delivery per file");
            let mut sink = store.write_filled(&link_shape);
            let answer = fill(
                &mut source,
                Relation::TokenLink,
                &subset,
                &mut words,
                &mut sink,
            );
            if matches!(answer, FactAnswer::Answered(_))
                && let Ok(slot) = sink.filled()
            {
                let table = store.bound(&slot);
                let rows =
                    u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
                observed.filled_rows = observed.filled_rows.saturating_add(rows);
            }

            if let Some(&(first_src, _)) = file.links.first() {
                let mut keyed_sink = store.write_filled(&link_shape);
                let key_demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key: CellWord::from(u64::from(
                        encoder.node_id(file_id, Position::from(first_src)),
                    )),
                };
                let keyed_answer = fill(
                    &mut source,
                    Relation::TokenLink,
                    &key_demand,
                    &mut words,
                    &mut keyed_sink,
                );
                if matches!(keyed_answer, FactAnswer::Answered(_))
                    && let Ok(slot) = keyed_sink.filled()
                {
                    let table = store.bound(&slot);
                    let rows =
                        u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
                    observed.keyed_rows = observed.keyed_rows.saturating_add(rows);
                }
            }

            let mut named_sink = store.write_filled(&named_prepared);
            let named_req = NamedRequest {
                relations: &[&NAMED_SCHEMA],
                words: &mut named_words,
            };
            let replies = named(&mut source, named_req, &mut [&mut named_sink]);
            if replies.first() == Some(&Ok(FileRows::Complete))
                && let Ok(slot) = named_sink.filled()
            {
                let table = store.bound(&slot);
                let rows =
                    u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
                observed.named_rows = observed.named_rows.saturating_add(rows);
            }

            for node_idx in 0_u32..2_u32 {
                let render_req = RenderRequest {
                    node: Position::from(node_idx),
                    context: &context,
                };
                let outcome = FileFactsServicePort::render(&mut source, render_req, &mut words);
                if matches!(outcome, Ok(RenderOutcome::Rendered(_))) {
                    observed.rendered = observed.rendered.saturating_add(1_u64);
                }
            }
        }
        observed.syntax_errors = diag_counter.count;
        (observed.linked_count, observed.declarations_match) =
            self.run_linked_port_dispatch(&mut symbols, &mut observed.project_rows);
        observed
    }

    /// Exercises `link!` and `LanguagePortService` (`LanguagePort`) over the corpus manifest inventory.
    fn run_linked_port_dispatch(
        &self,
        symbols: &mut Symbols,
        row_sink: &mut ProjectFileRows,
    ) -> (u64, bool) {
        let fixture = &self.fixture;
        let kit = &self.kit;
        let Ok(connection) = link!(
            "bench-lang",
            walk: connection_fake::ConnFactory(kit.clone(),self.worker.1.clone()),
            project: ConnProject,
            dictionaries: self.worker.1.clone(),
            cells: cells::factory::new(kit.clone()),
            catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
            instruments: kit.clone(),
            register: &mut ryo_language::walk::concepts::registrar::factory::new(token_words::factory::new(crate::author_fixture::table(),Off),self.trees.clone(),kit.clone()),
        ) else {
            return (0_u64, false);
        };
        let support = WalkEngineServicePort::render_support(connection.walk.as_ref());
        assert_eq!(
            support,
            ryo_language::connection::types::RenderSupport::Supported,
            "bench walk declares syntax rendering support"
        );
        let per_file = LinkedServicePort::per_file_support(connection.project.as_ref());
        assert_eq!(
            per_file,
            PerFileSupport::Unsupported,
            "bench project declares no per-file support"
        );
        let relations = LinkedServicePort::per_file_relations(connection.project.as_ref());
        assert_eq!(
            relations,
            &[],
            "bench project declares no per-file relations"
        );
        let declarations = linked_declarations(&connection);
        let requested = [connection.project.coverage(Relation::AnalyzedSource)];
        let selection =
            ManifestServicePort::select(&manifest::factory::new(Off), requested.into_iter());
        assert_eq!(selection, WantedMatch::Matched);
        NumberedReaderServicePort::release_tree(&mut connection.walk.open());
        TypedReaderServicePort::release_tree(&mut connection.walk.open_typed());
        let registry = languages::factory::new(
            Languages(vec![connection]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        );
        let languages = LanguagesServicePort::connections(&registry).len();
        assert_eq!(languages, 1);
        let skipped = LanguagesServicePort::skipped(&registry).is_empty();
        assert!(skipped);
        let reads = LanguagesServicePort::reads(&registry, SourcePath::from("Cargo.toml"));
        assert_eq!(reads, Recognition::Reads);
        let port = language_port::factory::new(
            registry,
            project_rows::factory::new(kit.clone()),
            kit.clone(),
        );
        let declarations_match = declarations && port.unknown_reasons().0.is_empty();
        let linked = LanguagePortServicePort::connections(&port).len();
        assert_eq!(
            linked, 1_usize,
            "linked port exposes the registered connection"
        );
        let linked_count = u64::try_from(port.linked().0.len()).unwrap_or(u64::MAX);
        assert_eq!(linked_count, 1_u64, "linked language list has one entry");
        let vocabs = port.kind_vocabularies();
        assert_eq!(
            vocabs.0.len(),
            1_usize,
            "kind_vocabularies matches registered language count"
        );
        let manifests: Vec<ManifestFile> = fixture
            .manifests
            .iter()
            .map(|manifest| ManifestFile {
                path: FilePath::from(manifest.path.clone()),
                text: ManifestText::from(String::new()),
            })
            .collect();
        let files: Vec<FilePath> = fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        let notes: Vec<FileNote> = fixture
            .files
            .iter()
            .map(|_| FileNote::Written {
                language: LanguageNumber::from(0_u32),
                notes: Bytes::default(),
            })
            .collect();
        if let Some(first_manifest) = manifests.first() {
            let reading: ManifestReading = port.reads_manifest(&first_manifest.path);
            let expected_reading = if MANIFEST_NAMES
                .iter()
                .any(|name| first_manifest.path.as_ref().ends_with(<&str>::from(*name)))
            {
                ManifestReading::Read
            } else {
                ManifestReading::NotRead
            };
            assert_eq!(
                reading, expected_reading,
                "reads_manifest agrees with declared MANIFEST_NAMES"
            );
        }
        let to_read = ProjectToRead {
            root: &RootPath::from("/repo".to_owned()),
            repository: Repository::Given,
            search_scope: &ProjectSearchScope::Undeclared,
            given_inventory: &GivenProjectInventory::default(),
            observed_entries: &ObservedEntries::default(),
            manifests: &manifests,
            files: &files,
            notes: &notes,
            wanted: &[Relation::AnalyzedSource],
        };
        let entries = port.project_entries(&to_read);
        assert_eq!(entries.0.len(), manifests.len(), "entries match manifests");
        let mut resolved_rows = ProjectFileRows::default();
        let answer = port.project(&to_read, symbols, &mut resolved_rows);
        ProjectRowsServicePort::deliver(&project_rows::factory::new(Off), resolved_rows, row_sink);
        assert!(
            matches!(answer, Ok(resolved) if resolved.refused.is_empty()),
            "linked port project resolves cleanly"
        );
        (linked_count, declarations_match)
    }
}

/// Divan growth workload timing `ConnectionService::file_source` `fill` + `named` over `count` rows
/// backed by local pooled mock tables.
pub(crate) fn fill_and_read(bencher: Bencher<'_, '_>, count: u32) {
    let mut store = store_table::open_worker(Off);
    let link_shape = store.prepare(&connection_fake::token_link_shape());
    let named_prepared = store.prepare(&connection_fake::named_shape());
    let row_count = usize::try_from(count).unwrap_or(usize::MAX);
    let links: Vec<(u32, u32)> = (0_u32..count)
        .map(|idx| (idx, idx.saturating_add(1_u32)))
        .collect();
    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let dictionaries = crate::fixture_symbols::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let mut named_words = dictionaries.layer(&FrozenDictionary::default());
    let selected = ConnWalk::new(Off, dictionaries.clone());
    let mut state = ConnFileState {
        file: FileId::from(1_u32),
        links,
        named_rows: row_count,
    };

    bencher.bench_local(|| {
        dictionaries.clear(&mut words);
        dictionaries.clear(&mut named_words);

        let encoder = cells::factory::new(Off);
        let policy = facts::factory::new(encoder, selected.instruments().clone());
        let provider = connection_fake::bind_facts(&policy, &selected);
        let mut source = provider.open(&mut state);

        let mut sink = store.write_filled(&link_shape);
        let _ans = fill(
            &mut source,
            Relation::TokenLink,
            &subset,
            &mut words,
            &mut sink,
        );
        let filled = sink.filled().map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });

        let mut named_sink = store.write_filled(&named_prepared);
        let req = NamedRequest {
            relations: &[&NAMED_SCHEMA],
            words: &mut named_words,
        };
        let _replies = named(&mut source, req, &mut [&mut named_sink]);
        let named = named_sink.filled().map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });
        let _observed = hint::black_box((filled, named));
    });
}

/// Check the linked contract through the public reader and project interfaces.
fn linked_declarations<W: WalkEngineServicePort, P: LinkedServicePort>(
    connection: &LanguageConnection<W, P>,
) -> bool {
    let walk = &connection.walk;
    let path = SourcePath::from("Cargo.toml");
    let screening = WalkEngineServicePort::source_words(walk.as_ref());
    walk.vocabulary() == WalkVocabulary::default()
        && usize::from(walk.kind_count()) == 4
        && walk.spells(KindBits::from(1)) == TextCarriage::Carries
        && walk.configuration_identity() == ParseConfigurationIdentity::default()
        && walk.includes_expansions(Relation::TokenLink) == Expansions::Excluded
        && walk.named_declarations() == std::slice::from_ref(&NAMED_SCHEMA)
        && walk.recognizes(path) == Recognition::Reads
        && walk.skips().is_empty()
        && walk.unknown_reasons().is_empty()
        && matches!(
            screening,
            ryo_language::connection::concepts::source_words::types::SourceWords::Undeclared
        )
        && walk.uses_project() == ProjectUse::Ignores
        && walk
            .capabilities()
            .contains(&OptionalCapability::Identifier)
        && connection.project.primary_role(path) == PrimaryFileRole::Configuration
}

impl Counterexample<ConnectionReplay> for ConnectionObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<ConnectionReplay>::change(&mut self.rendered)
    }
}

pub(crate) fn fill<F: FileFactsServicePort, T: TableFill>(
    facts: &mut F,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    writer: &mut T,
) -> FactAnswer {
    F::Fill::from((facts, writer)).fill(relation, demand, words)
}

fn named<F: FileFactsServicePort, T: TableFill>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    output: &mut [&mut T],
) -> Vec<Result<FileRows, WalkError>> {
    F::Named::from((facts, output)).named(request)
}

/// Register a checked pair of engines for the selected identity.
pub(crate) fn register<W: WalkEngineServicePort, P: LinkedServicePort>(
    kit: impl Instruments,
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P> {
    ConnectionServicePort::connect(
        language_connection::factory::new(walk, project, kit),
        name,
        build,
    )
}
