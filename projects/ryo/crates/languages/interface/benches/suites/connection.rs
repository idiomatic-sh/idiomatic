//! Replay and synthetic growth workloads for `connection`.

use crate::connection_fake::{
    ConnFileState, ConnProject, ConnTokenLinkFill, ConnWalk, MANIFEST_NAMES, NAMED_SCHEMA,
    STATIC_FIXED_NAMES,
};
use crate::language_capture::{LanguageFixture, check_operation_count, decode_capture};
use crate::store_table::open_worker;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::{
    AbsenceCause, Bytes, CellKind, CellWord, Cells as _, CellsService, ColumnNumber, ColumnSet,
    Connection as _, ConnectionService, Coverage, Demand, Dictionaries as _, FactAnswer,
    FactSource as _, FileCompleteness, FileId, FileNote, FilePath, FileRows, Fill,
    FillCompleteness, Fillers, FixedNames, FixedWord, GivenProjectInventory, KindBits,
    LanguageNumber, LanguagePort as _, LanguagePortService, LanguageRegistration, Languages,
    ManifestFile, ManifestReading, ManifestText, NameText, NamedRequest, ObservedEntries,
    OrdinaryRegistration, Position, ProjectFileRows, ProjectSearchScope, ProjectToRead, Relation,
    RenderContext, RenderOutcome, RenderRequest, Repository, RootPath, Rows, Symbols,
    SyntaxCompleteness, TextCarriage, TokenLinkRow, WalkVocabulary, link,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{
    intern::types::Dictionary,
    lookup::types::{FrozenDictionary, TextBytes},
};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as _,
};
use std::hint::black_box;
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

impl<I: Instruments, D: ryo_language::Dictionaries> Fillers for ConnWalk<I, D> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0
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
        ryo_language::KeyedFillDispatch::filled_keyed(
            &ConnTokenLinkFill {
                instruments: &self.0,
            },
            file,
            words,
            demand,
            rows,
        )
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
        ryo_language::NamedFills::Provider(|worker, file, request, out| {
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

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Carries
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

use crate::connection_fake::{
    SyntaxErrorCounter, build_diagnostic_tree, named_shape, token_link_shape,
};

/// Prepared state for one `ConnectionReplay` iteration.
pub(crate) struct ConnectionPrepared<I: Instruments, D, T> {
    /// Lookup factory configured by the selected kit.
    trees: T,
    /// Diagnostic operation bound before measurement.
    diagnostics: ryo_language::DiagnosticRowsService<I, D>,
    /// Connection worker and its dictionary operations.
    worker: ConnWalk<I, D>,
    /// Decoded corpus fixture.
    fixture: LanguageFixture,
    /// Measuring kit injected into `ConnectionService::file_source`, `link!`, and `linked`.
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

impl<I: Instruments, D: ryo_language::Dictionaries<Instruments = I>, T: ryo_language::FileTrees>
    ReplayCase<I, (I, D, T)> for ConnectionReplay
{
    const OPERATION: OperationId = OperationId::new("language.connection.fill_and_read");
    type Prepared = ConnectionPrepared<I, D, T>;
    type Expected = ConnectionObserved;
    type Output<'a> = ConnectionObserved;

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (I, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I, (I, D, T)>>::OPERATION,
            fixture.files.len(),
        )?;
        let (filled_rows, keyed_rows, named_rows, syntax_errors, rendered) =
            fixture.expected.connection();
        let mut project_rows = ProjectFileRows::new();
        for index in 0_usize..fixture.files.len() {
            let id = u32::try_from(index)
                .map_err(|error| ReplayError::new(format!("file index overflow {error}")))?;
            Rows::write(
                &mut project_rows,
                ryo_language::AnalyzedSourceRow {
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
                diagnostics: ryo_language::DiagnosticRowsService::new(
                    kit.clone(),
                    dictionaries.clone(),
                ),
                worker: ConnWalk(kit.clone(), dictionaries),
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
    let fixed_len = count.min(STATIC_FIXED_NAMES.len());
    let fixed_refs: Vec<NameText<'static>> = STATIC_FIXED_NAMES
        .iter()
        .take(fixed_len)
        .map(|&name| NameText::from(name))
        .collect();
    let fixed_names = FixedNames(fixed_refs);
    let mut fixed_checked = 0_u64;
    for idx in 0_usize..fixed_len {
        let place = u32::try_from(idx).unwrap_or(u32::MAX);
        let text_id = ConnectionService.fixed(&fixed_names, FixedWord::from(place));
        if u32::from(text_id) == place.saturating_add(1_u32) {
            fixed_checked = fixed_checked.saturating_add(1_u64);
        }
    }
    fixed_checked
}

impl<I: Instruments, D: ryo_language::Dictionaries<Instruments = I>, T: ryo_language::FileTrees>
    ConnectionPrepared<I, D, T>
{
    /// Runs the full connection workload on a fresh worker thread with local pooled mock tables.
    fn run_connection_batch(&self) -> ConnectionObserved {
        use ryo_language::DiagnosticRows as _;
        let fixture = &self.fixture;
        let dictionaries = &self.worker.1;
        let mut store = open_worker(Off);
        let link_shape = store.prepare(&token_link_shape());
        let named_prepared = store.prepare(&named_shape());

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

        for (idx, file) in fixture.files.iter().enumerate() {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let tree = build_diagnostic_tree(&self.trees, &file.events, fixture.vocab_kinds);
            self.diagnostics.syntax_error_rows(
                ryo_language::FileDiagnostics::from(tree.as_ref()),
                file_id,
                &mut words,
                &mut diag_counter,
            );

            let mut state = ConnFileState {
                file: file_id,
                links: file.links.clone(),
                named_rows: file.links.len(),
            };

            let mut source = ryo_language::connection::factory::new(&self.worker, &mut state);

            let mut sink = store.write_filled(&link_shape);
            let answer = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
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
                        CellsService.node_id(file_id, Position::from(first_src)),
                    )),
                };
                let keyed_answer = source.fill(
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
            let replies = source.named(named_req, &mut [&mut named_sink]);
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
                if matches!(
                    source.render(render_req, &mut words),
                    Ok(RenderOutcome::Rendered(_))
                ) {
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
            walk: crate::connection_fake::ConnFactory(kit.clone(),self.worker.1.clone()),
            project: ConnProject,
            dictionaries: self.worker.1.clone(),
            instruments: kit.clone(),
            register: &mut OrdinaryRegistration(ryo_language::SymbolTableService,self.trees.clone()),
        ) else {
            return (0_u64, false);
        };
        assert_eq!(
            connection.walk().render_support(),
            ryo_language::RenderSupport::Supported,
            "bench walk declares syntax rendering support"
        );
        assert_eq!(
            connection.project().per_file_support(),
            ryo_language::PerFileSupport::Unsupported,
            "bench project declares no per-file support"
        );
        assert_eq!(
            connection.project().per_file_relations(),
            &[],
            "bench project declares no per-file relations"
        );
        let declarations = linked_declarations(&connection);
        let port = LanguagePortService::new(Languages(vec![connection]), kit.clone());
        let declarations_match = declarations && port.unknown_reasons().0.is_empty();
        assert_eq!(
            port.connections().len(),
            1_usize,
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
    let mut store = open_worker(Off);
    let link_shape = store.prepare(&token_link_shape());
    let named_prepared = store.prepare(&named_shape());
    let row_count = usize::try_from(count).unwrap_or(usize::MAX);
    let links: Vec<(u32, u32)> = (0_u32..count)
        .map(|idx| (idx, idx.saturating_add(1_u32)))
        .collect();
    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let mut named_words = dictionaries.layer(&FrozenDictionary::default());
    let selected = ConnWalk(Off, dictionaries.clone());
    let mut state = ConnFileState {
        file: FileId::from(1_u32),
        links,
        named_rows: row_count,
    };

    bencher.bench_local(|| {
        dictionaries.clear(&mut words);
        dictionaries.clear(&mut named_words);

        let mut source = ryo_language::connection::factory::new(&selected, &mut state);

        let mut sink = store.write_filled(&link_shape);
        let _ans = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
        let filled = sink.filled().map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });

        let mut named_sink = store.write_filled(&named_prepared);
        let req = NamedRequest {
            relations: &[&NAMED_SCHEMA],
            words: &mut named_words,
        };
        let _replies = source.named(req, &mut [&mut named_sink]);
        let named = named_sink.filled().map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });
        let _observed = black_box((filled, named));
    });
}

use ryo_replay::{ComponentKit, RecordingKit};

use crate::store_table::{PreparedShape, Store, TestTable};
use ryo_table::table::{errors::TableError, types::RowNumber};
/// Replay one column demand on the second file, whose node IDs have a nonzero file half.
pub(crate) struct FillReplay;
/// Prepared file, word storage, demand and worker kit.
pub(crate) struct FillInput<D>(
    ConnFileState,
    Dictionary,
    Demand,
    ConnWalk<ComponentKit, D>,
    Store<Off>,
    PreparedShape,
);
impl<D: ryo_language::Dictionaries> ReplayCase<RecordingKit, (ComponentKit, D)> for FillReplay {
    const OPERATION: OperationId = OperationId::new("language.fill.token_link");
    type Prepared = FillInput<D>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<TestTable, TableError>);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries): (ComponentKit, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D)>>::OPERATION,
            capture,
            kit,
            dictionaries,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let FillInput(file, words, demand, selected, store, shape) = state;
        let mut sink = store.write_filled(shape);
        let mut source = ryo_language::connection::factory::new(&*selected, file);
        let answer = source.fill(Relation::TokenLink, demand, words, &mut sink);
        (answer, sink.filled())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "fill-extent",
            (actual.0 == FactAnswer::Answered(ryo_language::FillExtent::Asked))
                .then_some(())
                .ok_or_else(|| ReplayError::new("unexpected token-link fill extent")),
        );
        checks.check(
            "link-columns",
            actual
                .1
                .is_ok_and(|table| {
                    usize::from(table.width()) == expected.len()
                        && (0_u32..).zip(expected).all(|(column, words)| {
                            usize::from(table.rows()) == words.len()
                                && (0_u32..).zip(words).all(|(row, &word)| {
                                    u64::from(
                                        table
                                            .cell(RowNumber::from(row), ColumnNumber::from(column)),
                                    ) == word
                                })
                        })
                })
                .then_some(())
                .ok_or_else(|| ReplayError::new("token-link columns differ")),
        );
    }
}

impl<D: ryo_language::Dictionaries> FillInput<D> {
    /// Prepare the same file demand with the selected production owner.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: ComponentKit,
        dictionaries: D,
    ) -> Result<Preparation<Self, Vec<Vec<u64>>>, ReplayError> {
        check_operation_count(capture, operation, 1)?;
        let file = decode_capture(capture)?
            .files
            .into_iter()
            .nth(1)
            .ok_or_else(|| ReplayError::new("missing second file"))?;
        let expected = str::from_utf8(capture.file("token-link-columns.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines()
            .map(|line| {
                line.split_ascii_whitespace()
                    .map(|word| {
                        word.parse::<u64>()
                            .map_err(|error| ReplayError::new(error.to_string()))
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        if expected.len() != 5
            || file.links.is_empty()
            || expected
                .iter()
                .any(|column| column.len() != file.links.len())
        {
            return Err(ReplayError::new("invalid token-link column dimensions"));
        }
        let state = ConnFileState {
            file: FileId::from(1),
            named_rows: file.links.len(),
            links: file.links,
        };
        let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0)])));

        let words = dictionaries.layer(&FrozenDictionary::default());
        let mut store = open_worker(Off);
        let shape = store.prepare(&token_link_shape());
        Ok(Preparation {
            prepared: FillInput(
                state,
                words,
                demand,
                ConnWalk(kit, dictionaries),
                store,
                shape,
            ),
            expected,
        })
    }
}

/// Measure only publication of the written relation columns.
pub(crate) struct ColumnReplay;
impl<D: ryo_language::Dictionaries> ReplayCase<RecordingKit, (ComponentKit, D)> for ColumnReplay {
    const OPERATION: OperationId = OperationId::new("language.columns.submit");
    type Prepared = FillInput<D>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<TestTable, TableError>);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries): (ComponentKit, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D)>>::OPERATION,
            capture,
            kit,
            dictionaries,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <FillReplay as ReplayCase<RecordingKit, (ComponentKit, D)>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <FillReplay as ReplayCase<RecordingKit, (ComponentKit, D)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Check the linked contract through the public reader and project interfaces.
fn linked_declarations(connection: &ryo_language::LanguageConnection) -> bool {
    let walk = connection.walk();
    let path = ryo_language::SourcePath::from("Cargo.toml");
    walk.vocabulary() == WalkVocabulary::default()
        && usize::from(walk.kind_count()) == 4
        && walk.spells(KindBits::from(1)) == TextCarriage::Carries
        && walk.configuration_identity() == ryo_language::ParseConfigurationIdentity::default()
        && walk.includes_expansions(Relation::TokenLink) == ryo_language::Expansions::Excluded
        && walk.named_declarations() == std::slice::from_ref(&NAMED_SCHEMA)
        && walk.recognizes(path) == ryo_language::Recognition::Reads
        && walk.skips().is_empty()
        && walk.unknown_reasons().is_empty()
        && matches!(walk.source_words(), ryo_language::SourceWords::Undeclared)
        && walk.uses_project() == ryo_language::ProjectUse::Ignores
        && walk
            .capabilities()
            .contains(&ryo_language::OptionalCapability::Identifier)
        && connection.project().primary_role(path) == ryo_language::PrimaryFileRole::Configuration
}

/// Export the linked grammars once for a pinned registration, independent of file contents.
pub(crate) struct LinkedVocabularyReplay<const SINGLE: bool>;
impl<const SINGLE: bool> ReplayCase<RecordingKit> for LinkedVocabularyReplay<SINGLE> {
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "language.vocabulary.project"
    } else {
        "language.linked_vocabularies"
    });
    type Prepared = LanguagePortService<ComponentKit>;
    type Expected = String;
    type Output<'a> = ryo_relations::description::types::KindVocabularies;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        crate::connection_fake::linked_grammars::<SINGLE>(capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.kind_vocabularies()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let lines = crate::connection_fake::grammar_lines(actual);
        checks.check(
            "ordered-grammars",
            lines
                .iter()
                .map(String::as_str)
                .eq(expected.lines())
                .then_some(())
                .ok_or_else(|| ReplayError::new("linked grammar order or slots differ")),
        );
    }
}

/// Install one numbered walk and its project engine before any file is opened.
pub(crate) struct RegistrationReplay;
impl<D: ryo_language::Dictionaries<Instruments = ComponentKit>, T: ryo_language::FileTrees>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for RegistrationReplay
{
    const OPERATION: OperationId = OperationId::new("language.connection.register");
    type Prepared = Option<crate::connection_fake::Registration<D, T>>;
    type Expected = String;
    type Output<'a> = Option<ryo_language::LanguageConnection>;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            1,
        )?;
        crate::connection_fake::registration(trees, capture, kit, dictionaries)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (trees, name, build, walk, project) = state.take()?;
        let mut registrar = OrdinaryRegistration(ryo_language::SymbolTableService, trees);
        let inputs = (&mut registrar, name, build, walk, project);
        let pending =
            <OrdinaryRegistration<_, _> as LanguageRegistration<ComponentKit>>::Pending::from(
                inputs,
            );
        Some(ryo_language::RegistrationServicePort::register(pending))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "registration",
            crate::connection_fake::verify_registration(expected, actual),
        );
    }
}

impl ryo_replay::Counterexample<ConnectionReplay> for ConnectionObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<ConnectionReplay>::change(&mut self.rendered)
    }
}

use ryo_table::fill_writer::interface::FillWriterServicePort as _;
