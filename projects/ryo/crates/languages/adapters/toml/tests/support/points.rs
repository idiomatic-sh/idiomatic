//! Instrumentation points integration test: verifies `ryo_toml::linked(log)` enters and leaves
//! every TOML measuring point (`toml.walk.syntax`, `toml.walk.finished`) in balanced LIFO pairs.

use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageNaming, MeasurementCount, NoteRequest,
    OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use std::sync::{Arc, Mutex};

/// Walk and source-reader points expected once per accepted file.
const PROVIDER_POINTS: [&str; 3] = [
    "toml.walk.syntax",
    "language.source.prefix",
    "toml.walk.finished",
];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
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
            Event::Enter(name) => stack.push(name),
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
    check_vocabulary()?;
    check_value_writers()?;
    let log = PointLog::default();
    let linked =
        ryo_toml::linked(log.clone()).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-TOML file must return Err from walk");
    let after_declined = log.snapshot()?;
    assert_lifo_and_paired(&after_declined, sources.len());
    Ok(())
}

/// Build the expected partial project answer for an unavailable relation.
fn partial(cause: &str) -> ryo_language::FactAnswer {
    use ryo_language::{FactAnswer, FillerSentence, Missing, PartialRows};
    FactAnswer::Partial(PartialRows {
        scope: ryo_language::ReportScope::Project,
        cause: FillerSentence::from(cause.to_owned()),
        missing: Missing::Any,
    })
}

/// A string-only demand bypasses the document model. All later entry and
/// sequence rounds reuse one model, even when a value could only be read in part.
fn check_value_writers() -> Result<(), String> {
    use super::{contract::all_columns, tables_fake::ColumnSink};
    use ryo_language::{Catalog as _, CatalogService, FactAnswer, FillExtent, Relation};
    let complete = FactAnswer::Answered(FillExtent::Asked);
    let unreadable = partial(
        "the key has no value TOML reads: it is missing, or the library reads it only as a string it refuses",
    );
    let cases = [
        ("", 0, 0, 0, complete.clone(), complete.clone()),
        (
            "title = 'one'\narray = [1, 'two']\n",
            2,
            2,
            2,
            complete.clone(),
            complete.clone(),
        ),
        (
            "empty = \"\"\n",
            1,
            1,
            0,
            complete.clone(),
            complete.clone(),
        ),
        ("missing =\n", 0, 1, 0, complete.clone(), unreadable.clone()),
        (
            "bad = \"\\q\"\n",
            0,
            1,
            0,
            partial(
                "the library refused the string's escapes, or did not decode this file in this worker",
            ),
            unreadable,
        ),
    ];
    for (source, strings, entries, elements, string_answer, entry_answer) in cases {
        let log = PointLog::default();
        let linked =
            ryo_toml::linked(log.clone()).map_err(|err| format!("value writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("values.toml"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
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
        linked
            .walk()
            .open()
            .visit(
                request,
                &mut ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                    log.clone(),
                )),
                &mut Symbols::default(),
                &mut |file, _| {
                    for (relation, count, wanted) in batches {
                        let demand = all_columns(CatalogService.kinds(relation).len());
                        let mut first = ColumnSink::default();
                        let mut again = ColumnSink::default();
                        for rows in [&mut first, &mut again] {
                            let answer = file.facts.fill(relation, &demand, file.fact_words, rows);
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
                },
            )
            .map_err(|err| format!("value writer walk failed: {err:?}"))?;
        let events = log.snapshot()?;
        assert_value_order(&events, source);
    }
    Ok(())
}

/// The syntax-only writer precedes one model build shared by all modelled batches.
fn assert_value_order(events: &[Event], source: &str) {
    const STRING_FILL: &str = "ryo_toml::domain::relations::collections::relations::string_literal::item::StringLiteralItem.fill";
    const ENTRY_FILL: &str =
        "ryo_toml::domain::relations::collections::relations::entry::item::EntryItem.fill";
    const ELEMENT_FILL: &str = "ryo_toml::domain::relations::collections::relations::sequence_element::item::SequenceElementItem.fill";
    const PREFIX: &str = "language.source.prefix";
    const MODEL_CLEAR: &str = "ryo_toml::domain::model::service::ModelService.clear";
    // Preserve published replay labels across changes in reader ownership.
    const VISIT: &str = "ryo_toml::domain::documents::service::DocumentReader.visit_document";
    const RESET: &str = "ryo_toml::domain::key_slots::service::SlotReset.clear";
    const BUILD: &str = "ryo_toml::domain::walked_documents::service::FileViews.build";
    const STRING: &str =
        "ryo_toml::domain::walked_values::service::WalkedValuesService.string_literal_rows";
    const ENTRY: &str = "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows";
    const ELEMENT: &str =
        "ryo_toml::domain::walked_values::service::WalkedValuesService.sequence_element_rows";
    assert_lifo_and_paired(events, 1);
    let order = [
        PREFIX,
        STRING_FILL,
        STRING,
        STRING_FILL,
        STRING,
        ENTRY_FILL,
        BUILD,
        VISIT,
        ENTRY,
        ENTRY_FILL,
        ENTRY,
        ELEMENT_FILL,
        ELEMENT,
        ELEMENT_FILL,
        ELEMENT,
        MODEL_CLEAR,
        RESET,
    ];
    let measured: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(name) if order.contains(name) => Some(*name),
            Event::Enter(_) | Event::Leave(..) => None,
        })
        .collect();
    // No keys are retained by an empty document.
    let expected: Vec<_> = order
        .into_iter()
        .filter(|point| *point != RESET || !source.is_empty())
        .collect();
    assert_eq!(measured, expected, "batch order for {source}");
}

/// The selected grammar records inside vocabulary assembly on the same kit.
fn check_vocabulary() -> Result<(), String> {
    const VOCABULARY: &str = "ryo_toml::inbound::use_cases::walk::service::vocabulary";
    const KINDS: &str = "ryo_toml::domain::syntax::service::kind_names";
    let log = PointLog::default();
    let linked = ryo_toml::linked(log.clone()).map_err(|err| err.to_string())?;
    let before = log.snapshot()?.len();
    let _names = linked.walk().vocabulary();
    assert_eq!(
        log.snapshot()?.into_iter().skip(before).collect::<Vec<_>>(),
        [
            Event::Enter(VOCABULARY),
            Event::Enter(KINDS),
            Event::Leave(KINDS, 0),
            Event::Leave(VOCABULARY, 0),
        ],
        "the full vocabulary encloses exactly one ordered grammar read"
    );
    Ok(())
}
