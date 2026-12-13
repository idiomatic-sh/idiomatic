//! Replay and synthetic growth workloads for `connection`.

use crate::language_capture::{LanguageFixture, check_operation_count, decode_capture};
use crate::store_table::open_worker;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::{
    Bytes, CellKind, CellWord, Cells as _, CellsService, ColumnNumber, ColumnSet, Connection as _,
    ConnectionService, Demand, FactAnswer, FactSource as _, FileId, FileNote, FilePath, FileRows,
    FixedNames, FixedWord, GivenProjectInventory, KindBits, LanguageNumber, LanguagePort as _,
    LanguagePortService, Languages, ManifestFile, ManifestReading, ManifestText, NameText,
    NamedRequest, ObservedEntries, Position, ProjectFileRows, ProjectSearchScope, ProjectToRead,
    Relation, RenderContext, RenderOutcome, RenderRequest, Repository, RootPath, Rows, Symbols,
    link,
};
use ryo_language::{Dictionaries as _, DictionaryFactory};
use ryo_language::{
    FileFacts, FileSources as _, FileVisit, ParsedFile, ParsedVisit as _, WalkFiles,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{StoredRead as _, Tables as _};

use std::hint::black_box;

use crate::connection_fake::{ConnFileState, ConnProject, ConnWalk, MANIFEST_NAMES, NAMED_SCHEMA};

use crate::connection_fake::{ConnTokenLinkFill, STATIC_FIXED_NAMES};
use ryo_language::{
    AbsenceCause, Coverage, FileCompleteness, Fill, FillCompleteness, Fillers, SyntaxCompleteness,
    TextCarriage, TokenLinkRow, WalkVocabulary,
};
use ryo_symbols::{Intern as _, TextBytes};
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

impl<I: Instruments> Fillers for ConnWalk<I> {
    type Instruments = I;
    type File<'f> = ConnFileState;
    type Renderer = Self;

    ryo_relations::each_relation!(conn_no_fillers_except_token_link);

    fn token_link(
        instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        ConnectionService.filled_keyed::<ConnTokenLinkFill<I>>(
            instruments,
            file,
            words,
            demand,
            rows,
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

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            let mut replies = Vec::with_capacity(request.relations.len());
            let file_word = CellWord::from(u64::from(u32::from(file.file)));
            for (schema, sink) in request.relations.iter().zip(out.iter_mut()) {
                let label_word = request
                    .words
                    .intern(TextBytes::from(<&str>::from(schema.name).as_bytes()));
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

    fn notes(&self) -> ryo_language::FileNotes<Self> {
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
pub(crate) struct ConnectionPrepared<I> {
    /// Decoded corpus fixture.
    fixture: LanguageFixture,
    /// Measuring kit injected into `FileSources::file_source`, `link!`, and `linked`.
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

impl<I: Instruments> ReplayCase<I> for ConnectionReplay {
    const OPERATION: OperationId = OperationId::new("language.connection.fill_and_read");
    type Prepared = ConnectionPrepared<I>;
    type Expected = ConnectionObserved;
    type Output<'a> = ConnectionObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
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
            prepared: ConnectionPrepared { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let fixture = &state.fixture;
        let kit = state.kit.clone();
        std::thread::scope(|scope| {
            scope
                .spawn(move || run_connection_batch(fixture, &kit))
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

/// Runs the full connection workload on a fresh worker thread with local pooled mock tables.
fn run_connection_batch<I>(fixture: &LanguageFixture, kit: &I) -> ConnectionObserved
where
    I: Instruments,
{
    let mut store = open_worker(Off);
    let link_shape = store.prepare(&token_link_shape());
    let named_prepared = store.prepare(&named_shape());

    let mut observed = ConnectionObserved {
        fixed_checked: check_fixed_names(fixture.fixed_names.len()),
        ..ConnectionObserved::default()
    };

    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let context = RenderContext::from("expr".to_owned());
    let mut words = DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
    let mut named_words = DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
    let mut symbols = Symbols::default();
    let mut diag_counter = SyntaxErrorCounter::default();

    for (idx, file) in fixture.files.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let tree = build_diagnostic_tree(kit, &file.events, fixture.vocab_kinds);
        ConnectionService.syntax_error_rows(&tree, file_id, &mut words, &mut diag_counter);

        let mut state = ConnFileState {
            file: file_id,
            links: file.links.clone(),
            named_rows: file.links.len(),
        };
        let sources = WalkFiles::new(&ConnWalk(std::marker::PhantomData), kit);
        {
            let mut source = sources.file_source(&mut state);

            let mut sink = store.write_filled(&link_shape);
            let answer = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
            if matches!(answer, FactAnswer::Answered(_))
                && let Ok(slot) = store.filled(sink)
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
                    && let Ok(slot) = store.filled(keyed_sink)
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
                && let Ok(slot) = store.filled(named_sink)
            {
                let table = store.bound(&slot);
                let rows =
                    u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
                observed.named_rows = observed.named_rows.saturating_add(rows);
            }
        }
        let mut render = RenderVisit {
            context: &context,
            words: &mut words,
            rendered: &mut observed.rendered,
        };
        sources.bind(&mut render).visit(ParsedFile {
            file: file_id,
            source: ryo_language::ByteSlice::from(file.source.as_slice()),
            tree: &tree,
            path: ryo_language::SourcePath::from(file.path.as_str()),
            state: &mut state,
        });
    }
    observed.syntax_errors = diag_counter.count;
    (observed.linked_count, observed.declarations_match) =
        run_linked_port_dispatch(fixture, kit, &mut symbols, &mut observed.project_rows);
    observed
}

/// Render the captured nodes through the same bound visitor used by the reader.
struct RenderVisit<'a, I> {
    /// Render request context.
    context: &'a RenderContext,
    /// Per-file dictionary.
    words: &'a mut Dictionary<I>,
    /// Verified render count.
    rendered: &'a mut u64,
}

impl<I: Instruments> FileVisit for RenderVisit<'_, I> {
    type Instruments = I;
    fn visit<F>(&mut self, file: FileFacts<'_, I, F>)
    where
        F: ryo_language::FactSource<Instruments = I>,
    {
        for node_idx in 0_u32..2_u32 {
            let render_req = RenderRequest {
                node: Position::from(node_idx),
                context: self.context,
            };
            if matches!(
                file.facts.render(render_req, self.words),
                Ok(RenderOutcome::Rendered(_))
            ) {
                *self.rendered = self.rendered.saturating_add(1_u64);
            }
        }
    }
}

/// Exercises `link!` and `LanguagePortService` (`LanguagePort`) over the corpus manifest inventory.
fn run_linked_port_dispatch<I>(
    fixture: &LanguageFixture,
    kit: &I,
    symbols: &mut Symbols,
    row_sink: &mut ProjectFileRows,
) -> (u64, bool)
where
    I: Instruments,
{
    let Ok(connection) = link!(
        "bench-lang",
        walk: ConnWalk(std::marker::PhantomData),
        project: ConnProject,
        dictionaries: DictionaryFactory::new(kit.clone()),
        instruments: kit.clone(),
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

/// Divan growth workload timing `FileSources::file_source` `fill` + `named` over `count` rows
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
    let mut words = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    let mut named_words = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    let mut state = ConnFileState {
        file: FileId::from(1_u32),
        links,
        named_rows: row_count,
    };

    bencher.bench_local(|| {
        ryo_symbols::intern::service::clear(&mut words);
        ryo_symbols::intern::service::clear(&mut named_words);
        let sources = WalkFiles::new(&ConnWalk(std::marker::PhantomData), &Off);
        let mut source = sources.file_source(&mut state);

        let mut sink = store.write_filled(&link_shape);
        let _ans = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
        let filled = store.filled(sink).map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });

        let mut named_sink = store.write_filled(&named_prepared);
        let req = NamedRequest {
            relations: &[&NAMED_SCHEMA],
            words: &mut named_words,
        };
        let _replies = source.named(req, &mut [&mut named_sink]);
        let named = store.filled(named_sink).map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });
        let _observed = black_box((filled, named));
    });
}

use ryo_replay::{ComponentKit, RecordingKit};

use crate::store_table::{PreparedShape, Store, TestTable};
use ryo_table::{RowNumber, TableError};
/// Replay one column demand on the second file, whose node IDs have a nonzero file half.
pub(crate) struct FillReplay;
/// Prepared file, word storage, demand and worker kit.
pub(crate) struct FillInput(
    ConnFileState,
    Dictionary<ComponentKit>,
    Demand,
    ComponentKit,
    Store<Off>,
    PreparedShape,
);
impl ReplayCase<RecordingKit> for FillReplay {
    const OPERATION: OperationId = OperationId::new("language.fill.token_link");
    type Prepared = FillInput;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<TestTable, TableError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(Self::OPERATION, capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let FillInput(file, words, demand, kit, store, shape) = state;
        let mut sink = store.write_filled(shape);
        let sources = WalkFiles::new(&ConnWalk(std::marker::PhantomData), kit);
        let mut source = sources.file_source(file);
        let answer = source.fill(Relation::TokenLink, demand, words, &mut sink);
        (answer, store.filled(sink))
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

impl FillInput {
    /// Prepare the same file demand with the selected production owner.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: &RecordingKit,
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
        let kit = kit.at_point(operation.into());
        let words = DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
        let mut store = open_worker(Off);
        let shape = store.prepare(&token_link_shape());
        Ok(Preparation {
            prepared: FillInput(state, words, demand, kit, store, shape),
            expected,
        })
    }
}

/// Measure only publication of the written relation columns.
pub(crate) struct ColumnReplay;
impl ReplayCase<RecordingKit> for ColumnReplay {
    const OPERATION: OperationId = OperationId::new("language.columns.submit");
    type Prepared = FillInput;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<TestTable, TableError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(Self::OPERATION, capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        FillReplay::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        FillReplay::verify(expected, actual, checks);
    }
}

/// Check the linked contract through the public reader and project interfaces.
fn linked_declarations<I>(connection: &ryo_language::LanguageConnection<I>) -> bool
where
    I: Instruments,
{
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
    type Output<'a> = ryo_relations::KindVocabularies;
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
impl ReplayCase<RecordingKit> for RegistrationReplay {
    const OPERATION: OperationId = OperationId::new("language.connection.register");
    type Prepared = Option<crate::connection_fake::Registration>;
    type Expected = String;
    type Output<'a> = Option<ryo_language::LanguageConnection<ComponentKit>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        crate::connection_fake::registration(capture, kit.at_point("language.connection.register"))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (name, build, walk, project) = state.take()?;
        Some(walk.into_connection(name, build, project))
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
