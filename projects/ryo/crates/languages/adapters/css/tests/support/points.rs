//! Verifies that the instrumented provider enters and leaves
//! every CSS point (`css.walk.syntax`, `css.walk.finished`) in strict LIFO pairs.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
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
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::sync::{Arc, Mutex};

/// File views must open inside the worker's publication span.
const VIEW_OPEN: &str = "ryo_css::domain::file_view::service::FileViewService.open";

/// Expected CSS measurement point names.
const EXPECTED_POINTS: &[&str] = &["css.walk.syntax", "css.walk.finished", VIEW_OPEN];

/// One recorded enter or leave event.
#[derive(Clone, Debug)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count length.
    Leave(&'static str, usize),
}

/// Thread-safe `Instruments` recorder capturing point enter/leave events in order.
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

/// Verifies strict LIFO balance across all recorded events and confirms every expected CSS point
/// was entered and left in matched pairs.
fn assert_lifo_and_points_paired(events: &[Event], min_expected: usize) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => {
                if name == VIEW_OPEN {
                    assert_eq!(
                        stack.last(),
                        Some(&"css.walk.finished"),
                        "view opened outside the publication span"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, count) => {
                assert!(count < usize::MAX, "leave count must be bounded");
                let top = stack.pop();
                assert_eq!(
                    top,
                    Some(name),
                    "LIFO violation: left `{name}` while top of stack was `{top:?}`"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrumentation points left on stack: {stack:?}"
    );
    for &point in EXPECTED_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == point))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(recorded, _) if *recorded == point))
            .count();
        assert!(
            enters >= min_expected,
            "expected point {point} to be entered at least {min_expected} time(s), got {enters}"
        );
        assert_eq!(
            enters, leaves,
            "point {point} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Runs the CSS instrumentation point check across valid walks and a declined non-CSS walk.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_css::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 2] = [
        (
            "styles/base.css",
            b"/* header */\n@import \"theme.css\";\na { color: red; }\n",
        ),
        (
            "styles/theme.css",
            b".card { background: url(img/bg.png); }\n",
        ),
    ];
    // The source point predates reader injection. Count it per file to catch bypasses and duplicates.
    let prefix_reads = |events: &[Event]| {
        events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter("language.source.prefix")))
            .count()
    };
    let mut visited = 0;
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
        visited += 1;
        assert_eq!(
            prefix_reads(&log.snapshot()?),
            visited,
            "one source prefix per parse through {path}"
        );
    }

    let events = log.snapshot()?;
    assert_lifo_and_points_paired(&events, sources.len());

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.scss"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"$x: 1;\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-CSS file must return Err from walk");

    let after_error = log.snapshot()?;
    assert_eq!(
        prefix_reads(&after_error),
        visited,
        "declined path must not read a prefix"
    );
    assert_lifo_and_points_paired(&after_error, sources.len());
    Ok(())
}

/// Compare repeated ordered rows on a populated document and one without targets.
fn check_writer_rounds() -> Result<(), String> {
    const URLS: &str = "ryo_css::domain::tokens::service::emit_url_rows";
    const OWNERS: &str = "ryo_css::domain::nodes::service::emit_owned_string_rows";
    let writers = [
        (
            Relation::StaticImport,
            "ryo_css::domain::walked_targets::service::TargetWriter.static_import_rows",
        ),
        (
            Relation::Reference,
            "ryo_css::domain::walked_targets::service::TargetWriter.reference_rows",
        ),
        (
            Relation::StringLiteral,
            "ryo_css::domain::walked_targets::service::TargetWriter.string_literal_rows",
        ),
    ];
    let cases = [
        (
            "@import 'base.css'; a { background:url(img.png); content:'message'; }",
            [1, 1, 2],
        ),
        ("a {color:red}", [0, 0, 0]),
    ];
    for (source, expected) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.css"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        super::tables_fake::check_file(
            &mut linked.as_ref().walk.open(),
            request,
            &mut Symbols::default(),
            Batches {
                writers,
                expected,
                source,
            },
        )
        .map_err(|err| format!("writer walk failed: {err:?}"))?;
        let events = log.snapshot()?;
        assert_lifo_and_points_paired(&events, 1);
        let [(_, import), (_, reference), (_, literal)] = writers;
        let [imports, references, strings] = expected;
        let mut ordered = vec![import; 2 * (imports + 1)];
        for _ in 0..2 * (references + 1) {
            ordered.extend([reference, URLS]);
        }
        for _ in 0..2 * (strings + 1) {
            ordered.extend([literal, OWNERS]);
        }
        let actual: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Enter(name) if ordered.contains(name) => Some(*name),
                Event::Enter(_) | Event::Leave(..) => None,
            })
            .collect();
        assert_eq!(
            actual, ordered,
            "one pull per row and one for exhaustion on each traversal of {source}"
        );
    }
    Ok(())
}

/// Inspect one file with the selected worker's bound facts.
struct Batches<'a> {
    /// Relations paired with their writer points.
    writers: [(Relation, &'static str); 3],
    /// Expected row counts for the three writers.
    expected: [usize; 3],
    /// Source text supplied to the parser.
    source: &'a str,
}
impl CheckFile for Batches<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            writers,
            expected,
            source,
        } = self;

        for ((relation, _), count) in writers.into_iter().zip(expected) {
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
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Asked),
                    "{relation:?} on {source}"
                );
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
