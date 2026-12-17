//! Replays for registering a walk, projecting the vocabulary and resolving checked names.
use crate::connection_builder::Choice;
use crate::connection_fake::{
    ConnFactory, ConnFileState, ConnWalk, Registration, STATIC_FIXED_NAMES,
};
use crate::numbered_fake::BatchWalkFactory;
use instrumentation::Off;
use ryo_language::connection::concepts::facts;
use ryo_language::connection::concepts::facts::interface::FactsServicePort;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_language::walk::concepts::numbered::schema::NumberedWalk;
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
use std::sync::Arc;

use crate::{connection_fake, language_capture};
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::types::{FixedNames, FixedWord};
use ryo_language::connection::concepts::fixed::interface::FixedServicePort;
use ryo_language::connection::concepts::language_connection::types::LanguageConnection;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as _;
use ryo_language::connection::concepts::{language_port, languages, project_rows, vocabulary};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_relations::cells::interface::CellsServicePort as Cells;
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::table::types::NameText;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
type RegisteredWalk<D, T, S, E> =
    NumberedWalk<ConnFactory<ComponentKit, D>, ComponentKit, D, S, T, E>;
type TreeWalk<D, T, S, E> = NumberedWalk<BatchWalkFactory<ComponentKit>, ComponentKit, D, S, T, E>;
type Registry<D, T, S, E, P> =
    Languages<Choice<Arc<TreeWalk<D, T, S, E>>, Arc<RegisteredWalk<D, T, S, E>>>, P>;

/// Export the linked grammars once for a pinned registration, independent of file contents.
pub(crate) struct LinkedVocabularyReplay<const SINGLE: bool>;
impl<
    const SINGLE: bool,
    D: Dictionaries<Instruments = ComponentKit>,
    T: FileTrees,
    S: TokenWordsServicePort + Clone + Send + Sync + 'static,
    E: Cells + Clone + Send + Sync + 'static,
    P: LinkedServicePort + 'static,
    F: Fn() -> P,
> ReplayCase<RecordingKit, (ComponentKit, D, T, S, E, F)> for LinkedVocabularyReplay<SINGLE>
{
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "language.vocabulary.project"
    } else {
        "language.linked_vocabularies"
    });
    type Prepared = (Registry<D, T, S, E, P>, ComponentKit);
    type Expected = String;
    type Output<'a> = KindVocabularies;
    fn prepare(
        capture: &Capture,
        inputs: (ComponentKit, D, T, S, E, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T, S, E, F)>>::OPERATION,
            1,
        )?;
        connection_fake::linked_grammars::<SINGLE, _, _, _, _, _>(capture, inputs)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (registry, kit) = state;
        let registrations = languages::factory::new(
            registry.clone(),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        );
        language_port::factory::new(
            registrations,
            project_rows::factory::new(kit.clone()),
            kit.clone(),
        )
        .kind_vocabularies()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let lines = connection_fake::grammar_lines(actual);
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
    D: Dictionaries<Instruments = ComponentKit>,
    T: FileTrees,
    S: TokenWordsServicePort + Clone + Send + Sync + 'static,
    E: Cells + Clone + Send + Sync + 'static,
    P: LinkedServicePort + 'static,
    F: Fn() -> P,
> ReplayCase<RecordingKit, (ComponentKit, D, T, S, E, F)> for RegistrationReplay
{
    const OPERATION: OperationId = OperationId::new("language.connection.register");
    type Prepared = Option<Registration<D, T, S, E, P>>;
    type Expected = String;
    type Output<'a> = Option<LanguageConnection<RegisteredWalk<D, T, S, E>, P>>;
    fn prepare(
        capture: &Capture,
        inputs: (ComponentKit, D, T, S, E, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T, S, E, F)>>::OPERATION,
            1,
        )?;
        connection_fake::registration(capture, inputs)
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
        lookup: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            1,
        )?;
        let input = str::from_utf8(capture.file("request.txt")?)
            .map_err(|e| ReplayError::new(e.to_string()))?;
        let mut fields = input.lines();
        let Some(index) = fields.next() else {
            return Err(ReplayError::new("missing fixed word"));
        };
        let word = index
            .parse::<u32>()
            .map_err(|e| ReplayError::new(e.to_string()))?;
        let names = fields
            .map(|s| {
                STATIC_FIXED_NAMES
                    .iter()
                    .find(|&&n| n == s)
                    .map(|&n| NameText::from(n))
                    .ok_or_else(|| ReplayError::new("unregistered name"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if usize::try_from(word).map_or(true, |i| i >= names.len()) {
            return Err(ReplayError::new("fixed word out of bounds"));
        }
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|e| ReplayError::new(e.to_string()))?
            .trim()
            .parse::<u64>()
            .map_err(|e| ReplayError::new(e.to_string()))?;
        Ok(Preparation {
            prepared: (lookup, FixedNames(names), FixedWord::from(word)),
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
        let encoder = cells::factory::new(Off);
        let provider = facts::factory::new(&*selected, &encoder, selected.instruments());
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
