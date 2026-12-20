//! The `jsonc_parser` adapter of the syntax port: the port's contract rows run through it, then
//! the cases specific to it, including exact tree comparison against every RFC 8259 dump pinned in
//! `tests/fixtures/standard/`.
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{FileViewReadServicePort, FileViewServicePort};
use crate::domain::file_view::types::{
    DecodedString, DecodedToken, Decodings, ElementText, JsonFile, JsonScratch, JsonSyntax,
};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::wiring;

use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::DiagnosticRows as FileDiagnostics;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::MeasurementCount;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;
use ryo_language::SyntaxErrorRow;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// What a row reads: a text whose elements are listed, a text whose reports are listed, a text
/// held to a dump written out, or every file pinned.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// The elements of the text read as json with comments.
    Tree(&'static str),
    /// What the adapter reports of the text read in a dialect.
    Reports(&'static str, Dialect),
    /// A text and a dump of the standard's tree of it, written as the reference tool prints it.
    Standard(&'static str, &'static str),
    /// Every relation's input, corpus, suite, and allocation file pinned in `standard/`.
    Pinned,
}

/// Folder containing the independent RFC 8259 dumps.
const STANDARD: &str = "standard";
/// Rendered comparison output.
type Value = &'static str;
/// Test failure message.
type Failure = String;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_member_is_a_node_with_its_name_its_colon_and_its_value"),
        word: Word::Succeeds,
        input: || Input::Tree("{\"a\": 1}"),
        expect: Expect::Value(
            "json-text object begin-object member string name-separator ws number end-object",
        ),
    },
    Case {
        name: CaseName("an_array_is_a_node_around_its_values_and_commas"),
        word: Word::Succeeds,
        input: || Input::Tree("[true, null]"),
        expect: Expect::Value("json-text array begin-array true value-separator ws null end-array"),
    },
    Case {
        name: CaseName("comments_are_tokens_where_they_stand"),
        word: Word::Succeeds,
        input: || Input::Tree("// c\n[1, /* b */ 2]"),
        expect: Expect::Value(
            "json-text line-comment ws array begin-array number value-separator ws block-comment ws number end-array",
        ),
    },
    Case {
        name: CaseName("a_trailing_comma_is_a_token_of_its_array"),
        word: Word::Succeeds,
        input: || Input::Tree("[1,]"),
        expect: Expect::Value("json-text array begin-array number value-separator end-array"),
    },
    Case {
        name: CaseName("text_the_library_cannot_read_is_still_in_the_tree"),
        word: Word::Succeeds,
        input: || Input::Tree("{\"a\": ]"),
        expect: Expect::Value("json-text begin-object string name-separator ws end-array"),
    },
    Case {
        name: CaseName("a_comment_in_json_is_reported"),
        word: Word::Succeeds,
        input: || Input::Reports("{} // c", Dialect::Strict),
        expect: Expect::Value(
            "comments are not allowed in JSON (RFC 8259): only a file read as json with comments has them 3-7",
        ),
    },
    Case {
        name: CaseName("a_trailing_comma_in_json_is_reported"),
        word: Word::Succeeds,
        input: || Input::Reports("[1,]", Dialect::Strict),
        expect: Expect::Value(
            "a trailing comma is not allowed in JSON (RFC 8259): only a file read as json with comments has one 2-3",
        ),
    },
    Case {
        name: CaseName("a_file_with_no_value_in_json_is_reported"),
        word: Word::Succeeds,
        input: || Input::Reports("\n", Dialect::Strict),
        expect: Expect::Value("expected a value: a JSON text is one value (RFC 8259) 0-0"),
    },
    Case {
        name: CaseName("comments_trailing_commas_and_no_value_are_json_with_comments"),
        word: Word::Succeeds,
        input: || Input::Reports("// c\n[1,]\n", Dialect::Jsonc),
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("what_the_library_cannot_read_is_reported_in_both_dialects"),
        word: Word::Succeeds,
        input: || Input::Reports("{\"a\": [1, 2}", Dialect::Jsonc),
        expect: Expect::Value("Unexpected close brace on line 1 column 12 11-12"),
    },
    Case {
        name: CaseName("a_control_character_in_a_string_is_reported_in_both_dialects"),
        word: Word::Succeeds,
        input: || Input::Reports("[\"a\tb\"]", Dialect::Jsonc),
        expect: Expect::Value(
            "a control character in a string must be escaped (RFC 8259, section 7) 3-4",
        ),
    },
    Case {
        name: CaseName("a_tree_that_is_not_the_standards_is_a_difference"),
        word: Word::Succeeds,
        input: || {
            Input::Standard(
                "[1]",
                "json-text 0-3\n value 0-3\n  object 0-3\n   begin-object 0-1\n   end-object 2-3",
            )
        },
        expect: Expect::Value(
            "/json-text/array: we have `array 0-3`, the standard has `object 0-3`",
        ),
    },
    Case {
        name: CaseName(
            "every_pinned_relation_corpus_suite_and_allocation_file_has_the_standards_tree",
        ),
        word: Word::Succeeds,
        input: || Input::Pinned,
        expect: Expect::Value(""),
    },
];

/// The file tree the adapter walks `bytes` into, as a file read in `dialect`.
fn read(bytes: &[u8], dialect: Dialect) -> impl TreeRead {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &contracts::syntax(),
        &mut *builder,
        &crate::outbound::syntax::fixtures::contract::request(bytes, dialect),
        &mut JsonScratch::default(),
    );
    let _built = TreeRead::finished(builder).as_ref();
    table
}

/// Whether the table says something is wrong with the file: a diagnostic, or an `error` token.
fn says_wrong(table: &FileColumns) -> bool {
    usize::from(FileSummary::from(table).errors) > 0
        || (0..usize::from(FileSummary::from(table).elements)).any(|at| {
            let pos = Position::from(u32::try_from(at).unwrap_or(u32::MAX));
            Kind::from(Element::from((table, pos)).kind) == Kind::Extra(Extra::Error)
        })
}

/// Compares our tree of `bytes` in `dialect` against the RFC 8259 ABNF `dump`.
fn against(bytes: &[u8], dialect: Dialect, dump: &str) -> Option<String> {
    let elements = read(bytes, dialect);
    if dump.starts_with("refused") {
        return match dialect {
            Dialect::Strict => (!says_wrong(elements.as_ref()))
                .then(|| "the standard refuses it and we read it clean".to_owned()),
            Dialect::Jsonc => None,
        };
    }
    let mut tree = Vec::new();
    fixtures::ours(elements.as_ref(), Position::from(0_u32), &mut tree);
    match (tree.pop(), fixtures::dumped(dump)) {
        (Some(mine), Some(raw)) => {
            let mut theirs = Vec::new();
            fixtures::onto(&raw, &mut theirs);
            theirs
                .pop()
                .map_or(Some("the dump has no tree".to_owned()), |standard| {
                    fixtures::differences(&fixtures::bare(mine), &fixtures::bare(standard), "")
                })
        }
        (None, _) => Some("our tree has no root".to_owned()),
        (_, None) => Some("the dump does not read back".to_owned()),
    }
}

/// Collects every `.tree` dump pinned under `standard`, sorted.
fn pinned(standard: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder)
            .map_err(|err| format!("read dir {}: {err}", folder.display()))?;
        for entry in entries {
            let item = entry.map_err(|err| format!("read entry: {err}"))?;
            let path = item.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_some_and(|each| each == "tree") {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Collects `SyntaxErrorRow`s written by `ConnectionService::syntax_error_rows`.
struct Kept(Vec<SyntaxErrorRow>);

impl Rows<SyntaxErrorRow> for Kept {
    fn write(&mut self, row: SyntaxErrorRow) {
        self.0.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _cause: ReportText<'_>, _missing: Missing) {}
}

/// What the adapter reports of `text` read in `dialect`: each message and byte span, one per line.
fn reports(text: &str, dialect: Dialect) -> String {
    let table = read(text.as_bytes(), dialect);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut kept = Kept(Vec::new());
    for row in DiagnosticsServicePort::write_diagnostics(
        &ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        FileDiagnostics::from(table.as_ref()),
        FileId::from(0_u32),
        &mut words,
    ) {
        kept.write(row);
    }
    let lookup = &words;
    kept.0
        .iter()
        .map(|each| {
            let raw = <&[u8]>::from(TextBytes::from(
                &lookup[TextId::from(u32::from(each.message))],
            ));
            let msg = std::str::from_utf8(raw).unwrap_or_default();
            format!(
                "{msg} {}-{}",
                u32::from(each.span.start),
                u32::from(each.span.end)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Evaluates one `Input` scenario and returns the full owned string.
fn evaluate(given: Input) -> Result<String, Failure> {
    match given {
        Input::Tree(text) => Ok(crate::outbound::syntax::fixtures::contract::elements_of(
            QuietKit,
            &contracts::syntax(),
            text,
            Dialect::Jsonc,
        )
        .iter()
        .map(|(kind, _)| <&str>::from(NameText::from(*kind)))
        .collect::<Vec<_>>()
        .join(" ")),
        Input::Reports(text, dialect) => Ok(reports(text, dialect)),
        Input::Standard(text, dump) => {
            Ok(against(text.as_bytes(), Dialect::Strict, dump).unwrap_or_default())
        }
        Input::Pinned => {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let standard = fixtures.join(STANDARD);
            let dumps = pinned(&standard)?;
            if dumps.is_empty() {
                return Err("no pinned .tree dumps found under tests/fixtures/standard".to_owned());
            }
            let mut differing = Vec::new();
            for dump in dumps {
                let below = dump
                    .strip_prefix(&standard)
                    .map_err(|err| format!("strip prefix: {err}"))?
                    .with_extension("");
                let bytes = std::fs::read(fixtures.join(&below))
                    .map_err(|err| format!("read fixture {}: {err}", below.display()))?;
                let printed = std::fs::read_to_string(&dump)
                    .map_err(|err| format!("read dump {}: {err}", dump.display()))?;
                let shown = below
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                if let Some(found) = against(
                    &bytes,
                    Dialect::from(SourcePath::from(shown.as_str())),
                    &printed,
                ) {
                    differing.push(format!("{shown}: {found}"));
                }
            }
            Ok(differing.join("\n"))
        }
    }
}

/// Maps evaluated strings to static expectations without leaking heap memory.
fn subject(given: Input) -> Result<&'static str, Failure> {
    let value = evaluate(given)?;
    if let Some(matched) = CASES.iter().find_map(|case| match case.expect {
        Expect::Value(expected) if expected == value => Some(expected),
        Expect::Value(_) | Expect::Error(_) => None,
    }) {
        Ok(matched)
    } else {
        Err(format!("unexpected output: {value}"))
    }
}

/// Counts completed source reads independently of the parser's other measurements.
#[derive(Clone, Default)]
struct PrefixLog(Arc<AtomicUsize>);

impl Instruments for PrefixLog {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if start == PointName::from("language.source.prefix") {
            let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Keep the parser kit fixed and change only the selected source reader.
fn check_source_reader() {
    let parser = PrefixLog::default();
    let reader = PrefixLog::default();
    let source = r#"{"café":[true,1]}"#;
    let view = crate::domain::file_view::factory::new(
        parser.clone(),
        ryo_provider_fixtures::dictionaries(parser.clone()),
        crate::domain::syntax::factory::new(
            parser.clone(),
            ryo_provider_fixtures::cells(parser.clone()),
            FileTrees::lookup(&ryo_provider_fixtures::trees(parser.clone())).clone(),
        ),
    );
    let plain = super::factory::new(parser.clone(), view.clone(), wiring::source(QuietKit));
    let expected = fixtures::unicode_member();
    assert_eq!(
        crate::outbound::syntax::fixtures::contract::elements_of(
            parser.clone(),
            &plain,
            source,
            Dialect::Strict
        ),
        expected
    );
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);

    let measured = super::factory::new(parser.clone(), view, wiring::source(reader.clone()));
    let actual = crate::outbound::syntax::fixtures::contract::elements_of(
        parser.clone(),
        &measured,
        source,
        Dialect::Strict,
    );
    assert_eq!(actual, expected);
    assert_eq!(reader.0.load(Ordering::Relaxed), 1);
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);
}

fn projects_only_requested_tokens_across_files() {
    crate::outbound::syntax::fixtures::contract::check_projection(&contracts::syntax());
}

#[test]
fn succeeds() {
    projects_only_requested_tokens_across_files();
    check_source_reader();
    check_recording_view();
    crate::outbound::syntax::fixtures::contract::check(&contracts::syntax());
    cases::run(CASES, Word::Succeeds, subject);
}

/// A worker view that also traces the parser's decoded byte ranges and spellings.
#[derive(Clone)]
struct ObservedView<V> {
    inner: V,
    records: Arc<Mutex<Vec<(u32, u32, String)>>>,
}

impl<I, V> FileViewServicePort for ObservedView<V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;
    type Reader<'worker, 'f>
        = ObservedReader<'worker, 'f, Self>
    where
        Self: 'worker;

    fn kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> Kind {
        self.inner.kind(syntax, at)
    }
    fn children<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> &'f [Position] {
        self.inner.children(syntax, at)
    }
    fn parent(&self, syntax: &JsonSyntax<'_>, at: Position) -> Position {
        self.inner.parent(syntax, at)
    }
    fn between<'f>(&self, syntax: &JsonSyntax<'f>, start: Offset, end: Offset) -> ElementText<'f> {
        self.inner.between(syntax, start, end)
    }
    fn written<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> ElementText<'f> {
        self.inner.written(syntax, at)
    }
    fn decoded<'f>(&self, syntax: &JsonSyntax<'f>, at: Position) -> DecodedToken<'f> {
        self.inner.decoded(syntax, at)
    }
    fn span_at(&self, syntax: &JsonSyntax<'_>, at: Position) -> ByteSpan {
        self.inner.span_at(syntax, at)
    }
    fn node_cell(&self, syntax: &JsonSyntax<'_>, at: Position) -> NodeId {
        self.inner.node_cell(syntax, at)
    }
    fn word(&self, words: &mut Dictionary, text: ElementText<'_>) -> Symbol {
        self.inner.word(words, text)
    }
    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedString<'_>,
    ) {
        self.records.lock().expect("token log").push((
            u32::from(start),
            u32::from(end),
            text.0.to_owned(),
        ));
        self.inner.record(decodings, start, end, text);
    }
}

/// Opens a file through the observed worker.
struct ObservedReader<'worker, 'f, W> {
    /// Instrumented test worker.
    worker: &'worker W,
    /// Reusable file storage.
    scratch: &'f mut JsonScratch,
}

impl<'worker, 'f, W> From<(&'worker W, &'f mut JsonScratch)> for ObservedReader<'worker, 'f, W> {
    fn from((worker, scratch): (&'worker W, &'f mut JsonScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, I: Instruments, V> FileViewReadServicePort<'f, I>
    for ObservedReader<'_, 'f, ObservedView<V>>
where
    V: FileViewServicePort<Instruments = I>,
{
    fn open(self, table: &'f FileColumns, request: &WalkRequest<'f>) -> JsonFile<'f> {
        V::Reader::from((&self.worker.inner, self.scratch)).open(table, request)
    }
}

/// Run the same parser with a traceable view, checking decoded input and unmodified output.
fn check_recording_view() {
    let kit = QuietKit;
    let source = r#"{"k":"a\nb","n":7}"#;
    let view = crate::domain::file_view::factory::new(
        kit,
        ryo_provider_fixtures::dictionaries(kit),
        crate::domain::syntax::factory::new(
            kit,
            ryo_provider_fixtures::cells(kit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(kit)).clone(),
        ),
    );
    let plain = super::factory::new(kit, view.clone(), wiring::source(kit));
    let expected = fixtures::escaped_value();
    assert_eq!(
        crate::outbound::syntax::fixtures::contract::elements_of(
            kit,
            &plain,
            source,
            Dialect::Strict
        ),
        expected
    );
    let records = Arc::new(Mutex::new(Vec::new()));
    let observed = super::factory::new(
        kit,
        ObservedView {
            inner: view,
            records: Arc::clone(&records),
        },
        wiring::source(kit),
    );
    assert_eq!(
        crate::outbound::syntax::fixtures::contract::elements_of(
            kit,
            &observed,
            source,
            Dialect::Strict
        ),
        expected
    );
    assert_eq!(
        *records.lock().expect("token log"),
        [
            (1, 4, "k".to_owned()),
            (5, 11, "a\nb".to_owned()),
            (12, 15, "n".to_owned())
        ]
    );
}
