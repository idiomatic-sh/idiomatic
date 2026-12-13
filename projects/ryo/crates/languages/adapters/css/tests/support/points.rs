//! Instrumentation points integration test: verifies `ryo_css::linked(log)` enters and leaves
//! every CSS point (`css.walk.syntax`, `css.walk.finished`) in strict LIFO pairs.

use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageNaming, MeasurementCount, NoteRequest,
    OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use std::sync::{Arc, Mutex};

/// Expected CSS measurement point names.
const EXPECTED_POINTS: &[&str] = &["css.walk.syntax", "css.walk.finished"];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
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
            Event::Enter(name) => stack.push(name),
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
    check_vocabulary()?;
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked =
        ryo_css::linked(log.clone()).map_err(|err| format!("ryo_css::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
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
    use super::{contract::all_columns, tables_fake::ColumnSink};
    use ryo_language::{Catalog as _, CatalogService, FactAnswer, FillExtent, Relation};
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
        let linked = ryo_css::linked(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.css"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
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
                    for ((relation, _), count) in writers.into_iter().zip(expected) {
                        let demand = all_columns(CatalogService.kinds(relation).len());
                        let mut first = ColumnSink::default();
                        let mut again = ColumnSink::default();
                        for rows in [&mut first, &mut again] {
                            let answer = file.facts.fill(relation, &demand, file.fact_words, rows);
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
                },
            )
            .map_err(|err| format!("writer walk failed: {err:?}"))?;
        let events = log.snapshot()?;
        assert_lifo_and_points_paired(&events, 1);
        let [(_, import), (_, reference), (_, literal)] = writers;
        let ordered = [
            import, import, reference, URLS, reference, URLS, literal, OWNERS, literal, OWNERS,
        ];
        let actual: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Enter(name) if ordered.contains(name) => Some(*name),
                Event::Enter(_) | Event::Leave(..) => None,
            })
            .collect();
        assert_eq!(actual, ordered, "one writer per request for {source}");
    }
    Ok(())
}

/// The selected grammar records inside vocabulary assembly on the same kit.
fn check_vocabulary() -> Result<(), String> {
    const VOCABULARY: &str = "ryo_css::inbound::use_cases::walk::service::vocabulary";
    const KINDS: &str = "ryo_css::domain::syntax::service::kind_names";
    let log = PointLog::default();
    let linked = ryo_css::linked(log.clone()).map_err(|err| err.to_string())?;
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
