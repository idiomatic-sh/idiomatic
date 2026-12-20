//! Replays for registering a walk, projecting the vocabulary and resolving checked names.

use crate::connection_factory::Choice;
use crate::connection_fake::{ConnFileState, ConnWalk, Registration, STATIC_FIXED_NAMES};
use instrumentation::Instruments;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRows, Fill, FillCompleteness,
};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::TokenLinkRow;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::KindBits;

use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as WalkEngine;
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_operators::prepare::types::{ColumnSet, Demand};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowNumber;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

use crate::{connection_fake, language_capture};
use ryo_language::author::types::{FixedNames, FixedWord};
use ryo_language::connection::concepts::fixed::interface::FixedServicePort;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::{language_port, languages, project_rows, vocabulary};
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::table::types::NameText;
/// Grammar alternatives used by the vocabulary replay.
type Registry<T, W, P> = Languages<Choice<T, W>, P>;
/// Assemble the complete registry before timing its projection.
pub(crate) fn linked_port<T, W, P>(
    (registry, kit): (Registry<T, W, P>, ComponentKit),
) -> impl LanguagePortServicePort
where
    T: WalkEngine + 'static,
    W: WalkEngine + 'static,
    P: LinkedServicePort + 'static,
{
    let registrations =
        languages::factory::new(registry, vocabulary::factory::new(kit.clone()), kit.clone());
    language_port::factory::new(registrations, project_rows::factory::new(kit.clone()), kit)
}
/// Export the linked grammars once for a pinned registration, independent of file contents.
pub(crate) struct LinkedVocabularyReplay<const SINGLE: bool>;
impl<
    const SINGLE: bool,
    T: WalkEngine + 'static,
    W: WalkEngine + 'static,
    A: FnOnce() -> Result<T, ReplayError>,
    B: FnOnce() -> Result<W, ReplayError>,
    P: LinkedServicePort + 'static,
    F: Fn() -> P,
    S: LanguagePortServicePort + 'static,
    G: FnOnce((Registry<T, W, P>, ComponentKit)) -> S,
> ReplayCase<RecordingKit, ((ComponentKit, A, B, F), G)> for LinkedVocabularyReplay<SINGLE>
{
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "language.vocabulary.project"
    } else {
        "language.linked_vocabularies"
    });
    type Prepared = S;
    type Expected = String;
    type Output<'a> = KindVocabularies;
    fn prepare(
        capture: &Capture,
        (inputs, assemble): ((ComponentKit, A, B, F), G),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, ((ComponentKit, A, B, F), G)>>::OPERATION,
            1,
        )?;
        let Preparation { prepared, expected } =
            connection_fake::linked_grammars::<SINGLE, _, _, _>(capture, inputs)?;
        Ok(Preparation {
            prepared: assemble(prepared),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.kind_vocabularies()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let lines = grammar_lines(actual);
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
impl<
    T: WalkEngine + 'static,
    W: WalkEngine + 'static,
    A: FnOnce() -> Result<T, ReplayError>,
    B: FnOnce() -> Result<W, ReplayError>,
    P: LinkedServicePort + 'static,
    F: Fn() -> P,
> ReplayCase<RecordingKit, (ComponentKit, A, B, F)> for RegistrationReplay
{
    const OPERATION: OperationId = OperationId::new("language.connection.register");
    type Prepared = Option<Registration<W, P>>;
    type Expected = String;
    type Output<'a> = Option<LanguageConnection<W, P>>;
    fn prepare(
        capture: &Capture,
        kit: (ComponentKit, A, B, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, A, B, F)>>::OPERATION,
            1,
        )?;
        connection_fake::registration(capture, (kit.0, kit.2, kit.3))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (kit, name, build, walk, project) = state.take()?;
        let connection = crate::suites::connection::register(kit, name, build, walk, project);
        Some(connection)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "registration",
            connection_fake::verify_registration(expected, actual),
        );
    }
}

/// Look up the second word of a pinned vocabulary.
pub(crate) struct FixedReplay;
impl<F: FixedServicePort + 'static> ReplayCase<RecordingKit, F> for FixedReplay {
    const OPERATION: OperationId = OperationId::new("language.fixed");
    type Prepared = (F, FixedNames, FixedWord);
    type Expected = u64;
    type Output<'a> = u64;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            1,
        )?;
        let input = str::from_utf8(capture.file("request.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut fields = input.lines();
        let Some(index) = fields.next() else {
            return Err(ReplayError::new("missing fixed word"));
        };
        let word = index
            .parse::<u32>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let names = fields
            .map(|spelling| {
                STATIC_FIXED_NAMES
                    .iter()
                    .find(|&&n| n == spelling)
                    .map(|&n| NameText::from(n))
                    .ok_or_else(|| ReplayError::new("unregistered name"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if usize::try_from(word).map_or(true, |i| i >= names.len()) {
            return Err(ReplayError::new("fixed word out of bounds"));
        }
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<u64>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: (kit, FixedNames(names), FixedWord::from(word)),
            expected,
        })
    }
    fn run((lookup, names, word): &mut Self::Prepared) -> u64 {
        u64::from(u32::from(lookup.fixed(names, *word)))
    }
    fn verify<'a>(expected: &u64, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "text-id",
            (*expected == actual)
                .then_some(())
                .ok_or_else(|| ReplayError::new("incorrect vocabulary offset")),
        );
    }
}
/// Replay one column demand on the second file, whose node IDs have a nonzero file half.
pub(crate) struct FillReplay;
/// Prepared file, word storage, demand and worker kit.
pub(crate) struct FillInput<D, T: WorkerTablesServicePort>(
    ConnFileState,
    Dictionary,
    Demand,
    ConnWalk<ComponentKit, D>,
    T,
    T::Prepared,
);
impl<D: Dictionaries, T: WorkerTablesServicePort + 'static>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for FillReplay
{
    const OPERATION: OperationId = OperationId::new("language.fill.token_link");
    type Prepared = FillInput<D, T>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<T::Validated, TableError>, &'a T);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, store): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            capture,
            kit,
            dictionaries,
            store,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let FillInput(file, words, demand, selected, store, shape) = state;
        let mut sink = store.write_filled(shape);
        let encoder = cells::factory::new(selected.instruments().clone());
        let policy = crate::numbering::facts(encoder, selected.instruments().clone());
        let provider = connection_fake::bind_facts(&policy, &*selected);
        let mut source = provider.open(file);
        let answer = crate::suites::connection::fill(
            &mut source,
            Relation::TokenLink,
            demand,
            words,
            &mut sink,
        );
        (answer, sink.filled(), store)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "fill-extent",
            (actual.0 == FactAnswer::Answered(FillExtent::Asked))
                .then_some(())
                .ok_or_else(|| ReplayError::new("unexpected token-link fill extent")),
        );
        checks.check(
            "link-columns",
            actual
                .1
                .is_ok_and(|slot| {
                    let table = actual.2.raw(&slot);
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

impl<D: Dictionaries, T: WorkerTablesServicePort + 'static> FillInput<D, T> {
    /// Prepare the same file demand with the selected production owner.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: ComponentKit,
        dictionaries: D,
        mut store: T,
    ) -> Result<Preparation<Self, Vec<Vec<u64>>>, ReplayError> {
        language_capture::check_operation_count(capture, operation, 1)?;
        let file = language_capture::decode_capture(capture)?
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
        let shape = store.prepare(&connection_fake::token_link_shape());
        Ok(Preparation {
            prepared: FillInput(
                state,
                words,
                demand,
                ConnWalk::new(kit, dictionaries),
                store,
                shape,
            ),
            expected,
        })
    }
}

/// Measure only publication of the written relation columns.
pub(crate) struct ColumnReplay;
impl<D: Dictionaries, T: WorkerTablesServicePort + 'static>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for ColumnReplay
{
    const OPERATION: OperationId = OperationId::new("language.columns.submit");
    type Prepared = FillInput<D, T>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a> = (FactAnswer, Result<T::Validated, TableError>, &'a T);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, store): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        FillInput::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            capture,
            kit,
            dictionaries,
            store,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <FillReplay as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <FillReplay as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Decode the ordered grammar slots after the measured projection.
pub(crate) fn grammar_lines(actual: KindVocabularies) -> Vec<String> {
    let mut lines = Vec::new();
    for grammar in actual.0 {
        lines.push(format!("language {:?}", String::from(grammar.language)));
        for kind in grammar.kinds {
            lines.push(format!("kind {:?}", String::from(kind)));
        }
        for field in grammar.fields {
            lines.push(format!("field {:?}", String::from(field)));
        }
        for fixed in grammar.fixed {
            lines.push(format!("fixed {:?}", String::from(fixed)));
        }
    }

    lines
}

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
        crate::suites::connection::keyed_links(
            &mut ryo_language::fills!(@bind &self.0,rows,ryo_language::walk::factory::new(self.instruments().clone())),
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
                    cells.0.clear();
                    cells.0.reserve(file.named_rows);
                    for row_idx in 0_usize..file.named_rows {
                        let cell = match column.kind {
                            CellKind::Symbol => label_cell,
                            CellKind::File => file_word,
                            CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag => {
                                CellWord::from(u64::try_from(row_idx).unwrap_or(u64::MAX))
                            }
                        };
                        cells.0.push(cell);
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
