//! Verifies that the instrumented provider enters and leaves
//! every TOML measuring point (`toml.walk.syntax`, `toml.walk.finished`) in balanced LIFO pairs.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::Missing;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::FillerSentence;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::sync::{Arc, Mutex};

/// File views must open inside the worker's publication span.
const VIEW_OPEN: &str = "ryo_toml::domain::file_view::service::FileViewService.open";

/// Walk and source-reader points expected once per accepted file.
const PROVIDER_POINTS: [&str; 4] = [
    "toml.walk.syntax",
    "language.source.prefix",
    "toml.walk.finished",
    VIEW_OPEN,
];

/// One recorded enter or leave event.
#[derive(Clone, Debug)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count length.
    Leave(&'static str, usize),
}

/// Thread-safe `Instruments` recorder capturing point enter/leave events.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared event log.
    events: Arc<Mutex<Vec<Event>>>,
}

impl PointLog {
    /// Returns a snapshot of recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log poisoned: {err}"))
    }
}

impl Instruments for PointLog {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(name));
        }
        name
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start, counts.len()));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Verifies strict LIFO nesting and exact pairing across all recorded events, and that every
/// declared TOML point was entered `expected_runs` times.
fn assert_lifo_and_paired(events: &[Event], expected_runs: usize) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => {
                if name == VIEW_OPEN {
                    assert_eq!(
                        stack.last(),
                        Some(&"toml.walk.finished"),
                        "view opened outside the publication span"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, count) => {
                assert!(count < usize::MAX, "invalid count len");
                let top = stack.pop();
                assert_eq!(
                    top,
                    Some(name),
                    "unbalanced LIFO leave for {name}; stack top was {top:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed measurement spans left on stack: {stack:?}"
    );
    for name in PROVIDER_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(recorded, _) if *recorded == name))
            .count();
        assert_eq!(
            enters, expected_runs,
            "expected point {name} to be entered {expected_runs} time(s), saw {enters}"
        );
        assert_eq!(
            enters, leaves,
            "point {name} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Runs the TOML instrumentation points check across valid and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    // A matching row set alone cannot certify either a fill or a tree projection.
    let complete = FactAnswer::Answered(FillExtent::Asked);
    assert!(
        !contract::matches_answer(Relation::Comment, None),
        "a fill must report coverage"
    );
    assert!(
        !contract::matches_answer(Relation::SyntaxTree, Some(&complete)),
        "a tree projection must have no fill answer"
    );
    check_value_writers()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_toml::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 2] = [
        (
            "Cargo.toml",
            b"[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("Cargo.lock", b"version = 4\n\n[[package]]\nname = \"a\"\n"),
    ];
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                source: ByteSlice::from(*bytes),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut symbols, &mut |_file, _syms| {})
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
    }

    let after_valid = log.snapshot()?;
    assert_lifo_and_paired(&after_valid, sources.len());

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.rs"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"fn main() {}\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-TOML file must return Err from walk");
    let after_declined = log.snapshot()?;
    assert_lifo_and_paired(&after_declined, sources.len());
    Ok(())
}

/// A string-only demand bypasses the document model. All later entry and
/// sequence rounds reuse one model, even when a value could only be read in part.
fn check_value_writers() -> Result<(), String> {
    let complete = FactAnswer::Answered(FillExtent::Asked);
    let partial = |cause: &str| {
        FactAnswer::Partial(PartialRows {
            origin: PartialOrigin::Unspecified,
            cause: FillerSentence::from(cause.to_owned()),
            missing: Missing::Any,
        })
    };
    let unreadable = partial(
        "the key has no value TOML reads: it is missing, or the library reads it only as a string it refuses",
    );
    let cases = [
        ("", [0, 0, 0, 0], complete.clone(), complete.clone()),
        (
            "# no assignments\n\n",
            [0, 0, 0, 0],
            complete.clone(),
            complete.clone(),
        ),
        (
            "items = [\n  1,\n  2,\n]\n",
            [1, 0, 1, 2],
            complete.clone(),
            complete.clone(),
        ),
        (
            "title = 'one'\narray = [1, 'two']\n",
            [2, 2, 2, 2],
            complete.clone(),
            complete.clone(),
        ),
        (
            "empty = \"\"\n",
            [1, 1, 1, 0],
            complete.clone(),
            complete.clone(),
        ),
        (
            "missing =\n",
            [1, 0, 1, 0],
            complete.clone(),
            unreadable.clone(),
        ),
        (
            "bad = \"\\q\"\n",
            [1, 0, 1, 0],
            partial(
                "the library refused the string's escapes, or did not decode this file in this worker",
            ),
            unreadable,
        ),
    ];
    for (source, [steps, strings, entries, elements], string_answer, entry_answer) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("value writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("values.toml"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let batches = [
            (Relation::StringLiteral, strings, &string_answer),
            (Relation::Entry, entries, &entry_answer),
            (Relation::SequenceElement, elements, &complete),
        ];
        super::tables_fake::check_file(
            &mut linked.as_ref().walk.open(),
            request,
            &mut Symbols::default(),
            ValueWriters { source, batches },
        )
        .map_err(|err| format!("value writer walk failed: {err:?}"))?;
        let events = log.snapshot()?;
        // A malformed literal still yields one partial result.
        let literals = strings + usize::from(string_answer != complete);
        assert_value_order(&events, source, [steps, literals, entries, elements]);
    }
    Ok(())
}

/// The syntax-only writer precedes one model build shared by all modelled batches.
fn assert_value_order(
    events: &[Event],
    source: &str,
    [steps, strings, entries, elements]: [usize; 4],
) {
    const VISIT: &str = "ryo_toml::domain::documents::service::DocumentReader.visit_document";
    const RESET: &str = "ryo_toml::domain::key_slots::service::SlotReset.clear";
    const BUILD: &str = "ryo_toml::domain::walked_documents::service::FileViews.build";
    const STRING: &str =
        "ryo_toml::domain::walked_values::service::WalkedValuesService.string_literal_rows";
    const ENTRY: &str = "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows";
    const ELEMENT: &str =
        "ryo_toml::domain::walked_values::service::WalkedValuesService.sequence_element_rows";
    assert_lifo_and_paired(events, 1);
    let measured: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(name) if [STRING, ENTRY, ELEMENT, BUILD, VISIT, RESET].contains(name) => {
                Some(*name)
            }
            Event::Enter(_) | Event::Leave(..) => None,
        })
        .collect();
    let mut order = vec![STRING; 2 * (strings + 1)];
    order.push(BUILD);
    order.extend(std::iter::repeat_n(VISIT, steps + 1));
    order.extend(std::iter::repeat_n(ENTRY, 2 * (entries + 1)));
    order.extend(std::iter::repeat_n(ELEMENT, 2 * (elements + 1)));
    if entries == 0 {
        assert_eq!(measured, order, "no populated key table to clear");
    } else {
        let expected: Vec<_> = order.into_iter().chain([RESET]).collect();
        assert_eq!(measured, expected, "batch order for {source}");
    }
}

/// Check stable partial and complete answers across repeated requests on one document.
struct ValueWriters<'a> {
    /// Input shown on assertion failures.
    source: &'a str,
    /// Expected row counts and answers for the three value writers.
    batches: [(Relation, usize, &'a FactAnswer); 3],
}
impl CheckFile for ValueWriters<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self { source, batches } = self;
        for (relation, count, wanted) in batches {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut first = ColumnSink::default();
            let mut again = ColumnSink::default();
            for rows in [&mut first, &mut again] {
                let answer =
                    super::tables_fake::fill(facts, relation, &demand, file.fact_words, rows);
                assert_eq!(&answer, wanted, "{relation:?} on {source}");
                assert_eq!(
                    rows.columns.first().map(Vec::len),
                    Some(count),
                    "{relation:?} on {source}"
                );
            }
            assert_eq!(
                first.columns, again.columns,
                "repeat {relation:?} on {source}"
            );
        }
    }
}
