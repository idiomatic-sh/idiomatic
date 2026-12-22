//! Replay and synthetic growth workloads for `connection`.
use crate::connection_fake::{
    ConnFileState, ConnProject, ConnWalk, FileMetadata, MANIFEST_NAMES, NAMED_SCHEMA,
    STATIC_FIXED_NAMES, SyntaxErrorCounter,
};
use crate::language_capture::LanguageFixture;
use crate::{connection_fake, language_capture, store_table};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::TokenDemand;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::concepts::token_words;
use ryo_language::author::concepts::token_words::types::TokenWordSpelling;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, FixedWord, GivenProjectInventory, ObservedEntries,
    PrimaryFileRole, ProjectSearchScope, Repository, RootPath, SourcePath, SyntaxCompleteness,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::declared::types::WantedMatch;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort, NamedFillServicePort as _,
    WorkerFactsServicePort as _,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::concepts::fixed::interface::FixedServicePort as _;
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
use ryo_language::connection::concepts::parsed_file_visit;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedFileVisitServicePort as _;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::concepts::{
    fixed, language_port, languages, manifest, project_rows, vocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::interface::ConnectionServicePort;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::LanguageBuild;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::{
    FactAnswer, FileRows, FillCompleteness, NamedRequest, ProjectUse, Recognition,
};
use ryo_language::link;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::prepare::types::{ColumnSet, Demand};
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::AnalyzedSourceRow;
use ryo_relations::catalog::schema::TokenLink;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::{
    DiagnosticRows as FileDiagnostics, FileColumns, KindBits, TokenText,
};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::hint;

/// Prepared state for one `ConnectionReplay` iteration.
pub(crate) struct ConnectionPrepared<I: Instruments, D, T, A> {
    /// Tree storage for the replayed files.
    trees: T,
    /// Selected syntax diagnostic policy.
    diagnostics: A,
    /// Language worker held for the current session.
    worker: ConnWalk<I, D>,
    /// Decoded files and manifest inventory.
    fixture: LanguageFixture,
    /// Recorder for the replay workload.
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
    let facts = crate::numbering::facts(cells::factory::new(Off), Off);
    let fixed_len = count.min(STATIC_FIXED_NAMES.len());
    let fixed_refs: Vec<NameText<'static>> = STATIC_FIXED_NAMES
        .iter()
        .take(fixed_len)
        .map(|&name| {
            let span = ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(u32::try_from(name.len()).unwrap_or(u32::MAX)),
            };
            let source = ValidatedSource::from(ByteSlice::from(name.as_bytes()));
            let prefix = <&str>::from(&source);
            let written = SymbolText::from((&source, span));
            assert_eq!(prefix, name, "validation must preserve the full fixed name");
            assert_eq!(
                written,
                SymbolText::Text(NameText::from(prefix)),
                "the span must select the entire fixed name"
            );
            let spelling = FactsServicePort::spelling(&facts, TokenText::AsWritten, &source, span);
            assert_eq!(
                spelling,
                TokenWordSpelling::Source(span),
                "fixed spelling must match the requested name"
            );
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
        let encoder = cells::factory::new(self.kit.clone());
        let delivery = parsed_file_visit::factory::new(
            crate::numbering::facts(encoder.clone(), self.kit.clone()),
            self.kit.clone(),
        );
        let policy = crate::numbering::facts(encoder.clone(), self.worker.instruments().clone());
        let provider = connection_fake::bind_facts(&policy, &self.worker);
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

            let mut source = provider.open(&mut state);
            let delivered = check_metadata(
                &mut source,
                tree.as_ref(),
                &mut words,
                &mut named_words,
                &mut symbols,
            );
            let validation = delivery.validate(Count::from(delivered));
            assert_eq!(validation, Ok(()), "one metadata delivery per file");
            let mut count_links = |demand: &Demand| {
                let mut sink = store.write_filled(&link_shape);
                let answer = fill(
                    &mut source,
                    Relation::TokenLink,
                    demand,
                    &mut words,
                    &mut sink,
                );
                if matches!(answer, FactAnswer::Answered(_))
                    && let Ok(slot) = sink.filled()
                {
                    let table = store.bound(&slot);
                    u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX)
                } else {
                    0
                }
            };
            observed.filled_rows = observed.filled_rows.saturating_add(count_links(&subset));
            if let Some(&(first_src, _)) = file.links.first() {
                let demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key: CellWord::from(u64::from(
                        encoder.node_id(file_id, Position::from(first_src)),
                    )),
                };
                observed.keyed_rows = observed.keyed_rows.saturating_add(count_links(&demand));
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

            let rendered = count_renders(&mut source, &context, &mut words);
            observed.rendered = observed.rendered.saturating_add(rendered);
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
            register: &mut ryo_language::walk::concepts::registrar::factory::new(token_words::factory::new(crate::author_fixture::table(),kit.clone()),self.trees.clone(),kit.clone()),
        ) else {
            return (0_u64, false);
        };
        let declarations = linked_declarations(&connection);
        let registry = languages::factory::new(
            Languages(vec![connection]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        );
        check_registry(&registry);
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
        let answer = port.project(&to_read, symbols, row_sink);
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
        let policy = crate::numbering::facts(encoder, *selected.instruments());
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
fn linked_declarations<W, P>(connection: &LanguageConnection<W, P>) -> bool
where
    W: WalkEngineServicePort,
    P: LinkedServicePort,
{
    let support = WalkEngineServicePort::render_support(connection.as_ref().walk.as_ref());
    assert_eq!(
        support,
        ryo_language::connection::types::RenderSupport::Supported,
        "bench walk declares syntax rendering support"
    );
    let per_file = LinkedServicePort::per_file_support(connection.as_ref().project.as_ref());
    assert_eq!(
        per_file,
        PerFileSupport::Unsupported,
        "bench project declares no per-file support"
    );
    let relations = LinkedServicePort::per_file_relations(connection.as_ref().project.as_ref());
    assert_eq!(
        relations,
        &[],
        "bench project declares no per-file relations"
    );
    let requested = [connection
        .as_ref()
        .project
        .coverage(Relation::AnalyzedSource)];
    let selection = ManifestServicePort::select(
        &manifest::factory::new(Off, crate::author_fixture::table()),
        requested.into_iter(),
    );
    assert_eq!(
        selection,
        WantedMatch::Matched,
        "the requested manifest relation is supported"
    );
    let walk = &connection.as_ref().walk;
    let path = SourcePath::from("Cargo.toml");
    let screening = WalkEngineServicePort::source_words(walk.as_ref());
    let mut forms = [WordForm::Identifier];
    WalkEngineServicePort::classify_source_words(
        walk.as_ref(),
        &[NameText::from("sample")],
        &mut forms,
    );
    walk.vocabulary() == WalkVocabulary::default()
        && forms == [WordForm::NotIdentifier]
        && usize::from(walk.kind_count()) == 4
        && walk.spells(KindBits::from(1)) == TextCarriage::Carries
        && walk.configuration_identity() == ParseConfigurationIdentity::default()
        && walk.node_id_demand() == TokenDemand::NodesOnly
        && walk.fill_demand(Relation::TokenLink) == FillDemand::Unwanted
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
            .0
            .contains(&OptionalCapability::Identifier)
        && connection.as_ref().project.primary_role(path) == PrimaryFileRole::Configuration
}

impl Counterexample<ConnectionReplay> for ConnectionObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<ConnectionReplay>::change(&mut self.rendered)
    }
}

/// Bind a catalog request to its output table.
pub(crate) fn fill<F, T>(
    facts: &mut F,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    writer: &mut T,
) -> FactAnswer
where
    F: FileFactsServicePort,
    T: TableFill,
{
    F::Fill::from((facts, writer)).fill(relation, demand, words)
}

/// Bind named requests to their ordered output tables.
fn named<F, T>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    output: &mut [&mut T],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FileFactsServicePort,
    T: TableFill,
{
    F::Named::from((facts, output)).named(request).0
}

/// Register a checked pair of engines for the selected identity.
pub(crate) fn register<W, P>(
    kit: impl Instruments,
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P>
where
    W: WalkEngineServicePort,
    P: LinkedServicePort,
{
    ConnectionServicePort::connect(
        language_connection::factory::new(walk, project, kit),
        name,
        build,
    )
}

/// Check that notes and completeness agree at the consumer boundary.
fn check_metadata(
    source: &mut impl FileFactsServicePort,
    tree: &FileColumns,
    words: &mut Dictionary,
    named_words: &mut Dictionary,
    symbols: &mut Symbols,
) -> usize {
    let syntax = FileFactsServicePort::completeness(&*source).syntax;
    assert_eq!(
        syntax,
        SyntaxCompleteness::Complete,
        "fixture syntax is complete"
    );
    let complete = FileFactsServicePort::fills_are_complete(&*source);
    assert_eq!(
        complete,
        FillCompleteness::Complete,
        "all catalog fills are available"
    );
    let mut notes = Bytes::default();
    FileFactsServicePort::notes(source, tree, ByteSlice::from(&b""[..]), &mut notes);
    let mut delivered = 0_usize;
    ConsumeServicePort::consume(
        FileMetadata(&*source, &mut delivered),
        NumberedFile {
            source: ByteSlice::default(),
            tree,
            words: &[],
            fact_words: words,
            named_words,
            fields: &FieldNames::default(),
            completeness: source.completeness(),
            notes: &notes,
        },
        symbols,
    );

    delivered
}

/// Replay both syntax-node requests against the same per-file source.
fn count_renders(
    source: &mut impl FileFactsServicePort,
    context: &RenderContext,
    words: &mut Dictionary,
) -> u64 {
    let mut count = 0_u64;
    for node_idx in 0_u32..2_u32 {
        let render_req = RenderRequest {
            node: Position::from(node_idx),
            context,
        };
        let outcome = FileFactsServicePort::render(source, render_req, words);
        if matches!(outcome, Ok(RenderOutcome::Rendered(_))) {
            count += 1;
        }
    }
    count
}
/// Check the registry before it is consumed by the project port.
fn check_registry(registry: &impl LanguagesServicePort) {
    let languages = LanguagesServicePort::connections(registry).len();
    assert_eq!(languages, 1, "one language was registered");
    let skipped = LanguagesServicePort::skipped(registry).0.is_empty();
    assert!(skipped, "no directory is skipped");
    let reads = LanguagesServicePort::reads(registry, SourcePath::from("Cargo.toml"));
    assert_eq!(
        reads,
        Recognition::Reads,
        "the linked language recognizes the manifest path"
    );
}

/// Exercise the whole-relation and keyed paths on the same bound reader.
pub(crate) fn keyed_links<T>(
    reader: &mut T,
    file: &mut T::File<'_>,
    words: &mut Dictionary,
    demand: &Demand,
) -> Fill
where
    T: KeyedFillDispatch<Relation = TokenLink>,
{
    KeyedFillDispatch::filled_keyed(reader, file, words, demand)
}
