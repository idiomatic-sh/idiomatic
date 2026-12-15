//! The `toml_parser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it,
//! including all 733 pinned ABNF tree dumps in `tests/fixtures/standard/`.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewReadServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    DecodedSlice, Decodings, TomlFile, TomlScratch, TomlSyntax, WrittenSlice,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, kind_name, kind_of, kinds};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::fixtures::contract::{check, elements_of, tree_of};
use ryo_language::{FileColumns, Position, TreeRead as _};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// What a row reads: a text whose elements are listed, a text held to a dump written out, or every file pinned.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Published diagnostics, including a suffix the parser cannot decode.
    Diagnostics(&'static [u8]),
    /// The elements of the text.
    Tree(&'static str),
    /// A text and a dump of the standard's tree of it, written as the reference tool prints it: our tree has the standard's, or not.
    Standard(&'static str, &'static str),
    /// Every relation's input, every file of the corpus and of the suite, and every file of the allocation test, whose tree the
    /// reference tool printed, pinned in `standard/`.
    Pinned,
}

/// Case input type.
type Input = Given;
/// The elements the adapter read the text into, in order, each as its kind; what differs from the standard's tree; or the pinned
/// files whose tree is not the standard's.
type Value = Cow<'static, str>;
/// Unit test failure.
type Failure = ();

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bad_utf8_suffix_does_not_hide_an_unclosed_header_in_the_prefix"),
        word: Word::Succeeds,
        input: || Given::Diagnostics(b"[package\n\xff"),
        expect: Expect::Value(Cow::Borrowed("2")),
    },
    Case {
        name: CaseName("a_complete_utf8_header_needs_no_diagnostic"),
        word: Word::Succeeds,
        input: || Given::Diagnostics(b"[package]\n"),
        expect: Expect::Value(Cow::Borrowed("0")),
    },
    Case {
        name: CaseName("a_key_value_is_a_node_with_its_key_and_its_value"),
        word: Word::Succeeds,
        input: || Given::Tree("a = 1"),
        expect: Expect::Value(Cow::Borrowed(
            "toml keyval key unquoted-key ws keyval-sep ws integer",
        )),
    },
    Case {
        name: CaseName("a_header_opens_a_table_that_holds_the_entries_below_it"),
        word: Word::Succeeds,
        input: || Given::Tree("[a . b]\nc = 'x'\n"),
        expect: Expect::Value(Cow::Borrowed(
            "toml std-table std-table-open key unquoted-key ws dot-sep ws unquoted-key std-table-close newline keyval key unquoted-key ws keyval-sep ws literal-string newline",
        )),
    },
    Case {
        name: CaseName("arrays_and_inline_tables_are_nodes_inside_the_key_value"),
        word: Word::Succeeds,
        input: || Given::Tree("a = [1, {b = true}] # c"),
        expect: Expect::Value(Cow::Borrowed(
            "toml keyval key unquoted-key ws keyval-sep ws array array-open integer array-sep ws inline-table inline-table-open keyval key unquoted-key ws keyval-sep ws boolean inline-table-close array-close ws comment",
        )),
    },
    Case {
        name: CaseName("text_the_parser_cannot_read_is_still_in_the_tree"),
        word: Word::Succeeds,
        input: || Given::Tree("a = \nb = hello\n"),
        expect: Expect::Value(Cow::Borrowed(
            "toml keyval key unquoted-key ws keyval-sep ws error newline keyval key unquoted-key ws keyval-sep ws error newline",
        )),
    },
    Case {
        name: CaseName("nesting_past_the_limit_is_read_no_deeper"),
        word: Word::Succeeds,
        input: || Given::Tree(NESTED),
        expect: Expect::Value(Cow::Borrowed(NESTED_TREE)),
    },
    Case {
        name: CaseName("a_tree_that_is_not_the_standards_is_a_difference"),
        word: Word::Succeeds,
        input: || {
            Given::Standard(
                "a = 1\n",
                "toml 0-6\n expression 0-5\n  ws 0-1\n newline 5-6",
            )
        },
        expect: Expect::Value(Cow::Borrowed(
            "/toml/keyval: we have `keyval 0-5`, the standard has `ws 0-1`",
        )),
    },
    Case {
        name: CaseName(
            "every_pinned_relation_corpus_suite_and_allocation_file_has_the_standards_tree",
        ),
        word: Word::Succeeds,
        input: || Given::Pinned,
        expect: Expect::Value(Cow::Borrowed("")),
    },
];

/// Arrays nested deeper than the library reads.
const NESTED: &str = "a = [[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]";

/// What the adapter reads `NESTED` into: eighty arrays, then the rest as text the parser could not read, and their closings.
const NESTED_TREE: &str = "toml keyval key unquoted-key ws keyval-sep ws array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open array array-open error error error error error error error error error error error array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close array-close";

/// One piece of a tree held to the standard's: its rule's name, the bytes it spans and the pieces under it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shape {
    /// Rule name.
    name: String,
    /// Start byte offset.
    start: u32,
    /// End byte offset.
    end: u32,
    /// Child shapes in source order.
    under: Vec<Shape>,
}

/// Builds a leaf `Shape` with no children.
fn leaf(name: &str, start: u32, end: u32) -> Shape {
    Shape {
        name: name.to_owned(),
        start,
        end,
        under: Vec::new(),
    }
}

/// `under` with the white space that touches joined: a run of it is one piece in the tree, whatever the rules that matched it.
fn merged(under: Vec<Shape>) -> Vec<Shape> {
    let mut joined: Vec<Shape> = Vec::new();
    for each in under {
        match joined.last_mut() {
            Some(last) if last.name == "ws" && each.name == "ws" && last.end == each.start => {
                last.end = each.end;
            }
            Some(_) | None => joined.push(each),
        }
    }
    joined
}

/// What the dump printed, read back: `<rule> <start>-<end>` a line, a rule's parts indented one more than it. Nothing when the text
/// is no dump.
fn dumped(dump: &str) -> Option<Shape> {
    let mut open: Vec<(usize, Shape)> = Vec::new();
    let mut root = None;
    let close = |stack: &mut Vec<(usize, Shape)>, built: &mut Option<Shape>| {
        let (_, done) = stack.pop()?;
        match stack.last_mut() {
            Some((_, parent)) => parent.under.push(done),
            None => *built = Some(done),
        }
        Some(())
    };
    for line in dump.lines() {
        let text = line.trim_start();
        let depth = line.len() - text.len();
        let (name, span) = text.split_once(' ')?;
        let (start, end) = span.split_once('-')?;
        while open.last().is_some_and(|(at, _)| *at >= depth) {
            close(&mut open, &mut root)?;
        }
        open.push((depth, leaf(name, start.parse().ok()?, end.parse().ok()?)));
    }
    while !open.is_empty() {
        close(&mut open, &mut root)?;
    }
    root
}

/// The standard's rule `raw` as the kinds of the language.
fn onto(raw: &Shape, out: &mut Vec<Shape>) {
    let name = if raw.name == "wschar" {
        "ws"
    } else {
        &raw.name
    };
    match kinds().find(|each| <&str>::from(kind_name(*each)) == name) {
        Some(Kind::Node(_)) => {
            let mut under = Vec::new();
            for each in &raw.under {
                onto(each, &mut under);
            }
            out.push(Shape {
                under: merged(under),
                ..leaf(name, raw.start, raw.end)
            });
        }
        Some(Kind::Token(_) | Kind::Extra(_)) => {
            let mut cursor = raw.start;
            for each in &raw.under {
                if each.start > cursor {
                    out.push(leaf(name, cursor, each.start));
                }
                onto(each, out);
                cursor = each.end;
            }
            if cursor < raw.end {
                out.push(leaf(name, cursor, raw.end));
            }
        }
        None => {
            for each in &raw.under {
                onto(each, out);
            }
        }
    }
}

/// Our tree at `at` as the standard has it: the entries below a header are in the table the header opens, and the standard's table
/// is the header alone, so they are put after it.
fn ours(tree: &FileColumns, at: Position, out: &mut Vec<Shape>) {
    let kind = kind_of(ryo_language::Element::from((tree, at)).kind);
    let span = ryo_language::Element::from((tree, at)).span;
    let (mut end, mut under, mut after) = (u32::from(span.end), Vec::new(), Vec::new());
    let header = matches!(kind, Kind::Node(Node::StdTable | Node::ArrayTable));
    let mut hoisting = false;
    for &each in ryo_language::Element::from((tree, at)).children {
        if hoisting {
            ours(tree, each, &mut after);
        } else {
            ours(tree, each, &mut under);
            let closes = matches!(
                kind_of(ryo_language::Element::from((tree, each)).kind),
                Kind::Token(Token::StdTableClose | Token::ArrayTableClose)
            );
            if header && closes {
                hoisting = true;
                end = u32::from(ryo_language::Element::from((tree, each)).span.end);
            }
        }
    }
    out.push(Shape {
        under: merged(under),
        ..leaf(<&str>::from(kind_name(kind)), u32::from(span.start), end)
    });
    out.extend(after);
}

/// What differs between our tree and the standard's, the first place found; nothing when they agree.
fn differences(mine: &Shape, theirs: &Shape, path: &str) -> Option<String> {
    let here = format!("{path}/{}", mine.name);
    if (&mine.name, mine.start, mine.end) != (&theirs.name, theirs.start, theirs.end) {
        return Some(format!(
            "{here}: we have `{} {}-{}`, the standard has `{} {}-{}`",
            mine.name, mine.start, mine.end, theirs.name, theirs.start, theirs.end
        ));
    }
    mine.under
        .iter()
        .zip(&theirs.under)
        .find_map(|(left, right)| differences(left, right, &here))
        .or_else(|| {
            (mine.under.len() != theirs.under.len()).then(|| {
                format!(
                    "{here}: we have {} pieces, the standard has {}",
                    mine.under.len(),
                    theirs.under.len()
                )
            })
        })
}

/// What differs between the tree of `bytes` and the standard's `dump`. A file the standard refuses has no tree to differ from: ours
/// must say it is refused, with a piece of text it could not read or a diagnostic.
fn against(bytes: &[u8], dump: &str) -> Option<String> {
    let tree = tree_of(
        &crate::fixtures::contracts::build_syntax(
            crate::fixtures::contract::QuietKit,
            crate::domain::file_view::factory::new(
                crate::fixtures::contract::QuietKit,
                ryo_language::testing::dictionaries::factory::new(
                    crate::fixtures::contract::QuietKit,
                ),
                ryo_language::CellsService,
            ),
        ),
        bytes,
    );
    if dump.starts_with("refused") {
        let count = u32::try_from(usize::from(
            ryo_language::FileSummary::from(tree.as_ref()).elements,
        ))
        .unwrap_or(u32::MAX);
        let says = usize::from(ryo_language::FileSummary::from(tree.as_ref()).errors) > 0
            || (0_u32..count).any(|raw| {
                kind_of(ryo_language::Element::from((tree.as_ref(), Position::from(raw))).kind)
                    == Kind::Extra(Extra::Error)
            });
        return (!says).then(|| "the standard refuses it and we read it clean".to_owned());
    }
    let mut built = Vec::new();
    ours(tree.as_ref(), Position::from(0_u32), &mut built);
    match (built.pop(), dumped(dump)) {
        (Some(mine), Some(raw)) => {
            let mut theirs = Vec::new();
            onto(&raw, &mut theirs);
            theirs
                .pop()
                .map_or(Some("the dump has no tree".to_owned()), |standard| {
                    differences(&mine, &standard, "")
                })
        }
        (None, _) => Some("our tree has no root".to_owned()),
        (_, None) => Some("the dump does not read back".to_owned()),
    }
}

/// The dumps pinned below `standard`, each with the file it was printed for, both by path below `fixtures`, sorted: a dump is its
/// file's path and `.tree`.
fn pinned(standard: &Path) -> Result<Vec<PathBuf>, ()> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder).map_err(drop)?;
        for entry in entries {
            let path = entry.map_err(drop)?.path();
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

/// Runs one adapter case.
fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Given::Diagnostics(bytes) => {
            let tree = tree_of(
                &crate::fixtures::contracts::build_syntax(
                    crate::fixtures::contract::QuietKit,
                    crate::domain::file_view::factory::new(
                        crate::fixtures::contract::QuietKit,
                        ryo_language::testing::dictionaries::factory::new(
                            crate::fixtures::contract::QuietKit,
                        ),
                        ryo_language::CellsService,
                    ),
                ),
                bytes,
            );
            Ok(Cow::Owned(
                usize::from(ryo_language::FileSummary::from(tree.as_ref()).errors).to_string(),
            ))
        }
        Given::Tree(text) => {
            let shown = elements_of(
                &crate::fixtures::contracts::build_syntax(
                    crate::fixtures::contract::QuietKit,
                    crate::domain::file_view::factory::new(
                        crate::fixtures::contract::QuietKit,
                        ryo_language::testing::dictionaries::factory::new(
                            crate::fixtures::contract::QuietKit,
                        ),
                        ryo_language::CellsService,
                    ),
                ),
                text,
            )
            .iter()
            .map(|(kind, _)| <&str>::from(kind_name(*kind)))
            .collect::<Vec<_>>()
            .join(" ");
            Ok(Cow::Owned(shown))
        }
        Given::Standard(text, dump) => {
            let found = against(text.as_bytes(), dump).unwrap_or_default();
            Ok(Cow::Owned(found))
        }
        Given::Pinned => {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let standard = fixtures.join("standard");
            let dumps = pinned(&standard)?;
            if dumps.is_empty() {
                return Err(());
            }
            let mut differing = Vec::new();
            for dump in dumps {
                let below = dump
                    .strip_prefix(&standard)
                    .map_err(drop)?
                    .with_extension("");
                let (Ok(bytes), Ok(printed)) = (
                    std::fs::read(fixtures.join(&below)),
                    std::fs::read_to_string(&dump),
                ) else {
                    return Err(());
                };
                if let Some(found) = against(&bytes, &printed) {
                    differing.push(format!("{}: {found}", below.display()));
                }
            }
            Ok(Cow::Owned(differing.join("\n")))
        }
    }
}

/// Counts completed prefix reads on one independently selected kit.
#[derive(Clone, Default)]
struct PrefixLog(Arc<AtomicUsize>);

impl ryo_language::Instruments for PrefixLog {
    type Start = ryo_language::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {
        if <&str>::from(start) == "language.source.prefix" {
            let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}

/// The parser must use its supplied reader and leave the parser kit free of prefix reads.
fn check_source_reader() {
    use ryo_language::{LosslessTreesService, SourceTextService};

    let recording = crate::domain::file_view::factory::new(
        PrefixLog::default(),
        ryo_language::testing::dictionaries::factory::new(PrefixLog::default()),
        ryo_language::CellsService,
    );
    let plain = parse_with(LosslessTreesService, recording.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = CountedTokens {
        inner: recording,
        calls: Arc::clone(&calls),
    };
    let observed = parse_with(LosslessTreesService, counted);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        ryo_language::FileSummary::from(observed.as_ref()).elements,
        ryo_language::FileSummary::from(plain.as_ref()).elements
    );
    let log = PrefixLog::default();
    let measured = parse_with(
        SourceTextService::owned(log.clone()),
        crate::domain::file_view::factory::new(
            PrefixLog::default(),
            ryo_language::testing::dictionaries::factory::new(PrefixLog::default()),
            ryo_language::CellsService,
        ),
    );
    assert_eq!(log.0.load(Ordering::Relaxed), 1);
    assert!(usize::from(ryo_language::FileSummary::from(plain.as_ref()).elements) > 1);
    assert_eq!(
        ryo_language::FileSummary::from(plain.as_ref()).elements,
        ryo_language::FileSummary::from(measured.as_ref()).elements
    );
    for id in 0..u32::try_from(usize::from(
        ryo_language::FileSummary::from(plain.as_ref()).elements,
    ))
    .expect("short input")
    {
        let at = Position::from(id);
        assert_eq!(plain.kind_of(at), measured.kind_of(at));
        assert_eq!(plain.span_of(at), measured.span_of(at));
        assert_eq!(plain.parent_of(at), measured.parent_of(at));
        assert_eq!(plain.field_of(at), measured.field_of(at));
    }
}

/// Track parser writes while preserving the decoded text and its source span.
#[derive(Clone)]
struct CountedTokens<T> {
    inner: T,
    calls: Arc<AtomicUsize>,
}

impl<T: FileViewServicePort<Instruments = PrefixLog>> FileViewServicePort for CountedTokens<T> {
    type Instruments = PrefixLog;
    type Reader<'worker, 'f>
        = ObservedReader<'worker, 'f, Self>
    where
        Self: 'worker;

    fn key_text<'a>(
        &self,
        tree: &TomlSyntax<'a>,
        at: Position,
    ) -> crate::domain::key_slots::types::KeyText<'a> {
        self.inner.key_text(tree, at)
    }
    fn kind(&self, syntax: &TomlSyntax<'_>, at: Position) -> Kind {
        self.inner.kind(syntax, at)
    }
    fn children<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> &'f [Position] {
        self.inner.children(syntax, at)
    }
    fn parent(&self, syntax: &TomlSyntax<'_>, at: Position) -> Position {
        self.inner.parent(syntax, at)
    }
    fn between<'f>(
        &self,
        syntax: &TomlSyntax<'f>,
        start: ryo_language::Offset,
        end: ryo_language::Offset,
    ) -> WrittenSlice<'f> {
        self.inner.between(syntax, start, end)
    }
    fn written<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> WrittenSlice<'f> {
        self.inner.written(syntax, at)
    }
    fn decoded<'f>(&self, syntax: &TomlSyntax<'f>, at: Position) -> Option<DecodedSlice<'f>> {
        self.inner.decoded(syntax, at)
    }
    fn span_at(&self, syntax: &TomlSyntax<'_>, at: Position) -> ryo_language::ByteSpan {
        self.inner.span_at(syntax, at)
    }
    fn node_cell(&self, syntax: &TomlSyntax<'_>, at: Position) -> ryo_language::NodeId {
        self.inner.node_cell(syntax, at)
    }
    fn word(
        &self,
        words: &mut ryo_language::Dictionary,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol {
        self.inner.word(words, text)
    }

    fn record(
        &self,
        decodings: &mut Decodings,
        start: ryo_language::Offset,
        end: ryo_language::Offset,
        text: DecodedSlice<'_>,
    ) {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.record(decodings, start, end, text);
    }
}

/// Opens a file through the observed worker.
struct ObservedReader<'worker, 'f, W> {
    /// Instrumented test worker.
    worker: &'worker W,
    /// Reusable file storage.
    scratch: &'f mut TomlScratch,
}

impl<'worker, 'f, W> From<(&'worker W, &'f mut TomlScratch)> for ObservedReader<'worker, 'f, W> {
    fn from((worker, scratch): (&'worker W, &'f mut TomlScratch)) -> Self {
        Self { worker, scratch }
    }
}

impl<'f, V> FileViewReadServicePort<'f, PrefixLog> for ObservedReader<'_, 'f, CountedTokens<V>>
where
    V: FileViewServicePort<Instruments = PrefixLog>,
{
    fn open(self, table: &'f FileColumns, request: &ryo_language::WalkRequest<'f>) -> TomlFile<'f> {
        V::Reader::from((&self.worker.inner, self.scratch)).open(table, request)
    }
}

/// Parse the same nonempty document with a separately observed parser kit.
fn parse_with(
    reader: impl ryo_language::Trees + Send + Sync + 'static,
    recording: impl FileViewServicePort<Instruments = PrefixLog>,
) -> impl ryo_language::TreeRead {
    use crate::domain::file_view::types::ParserScratch;
    use crate::outbound::syntax::fixtures::contract::{read, request};
    use ryo_language::{Count, FileTrees as _};

    let parser = PrefixLog::default();
    let adapter = super::factory::new(parser.clone(), recording, reader);
    let mut tree = ryo_language::testing::trees::factory::new(parser.clone()).empty();
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    let mut scratch = ParserScratch::default();
    read(
        &adapter,
        &mut *sink,
        &request(b"[package]\nname = \"demo\"\n"),
        &mut scratch,
    );
    assert_eq!(scratch.decodings.text.0, "demo");
    let _finished = ryo_language::TreeRead::finished(sink).as_ref();
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);
    tree
}

/// The recursion limit applies to nested values. A flat key can have more parts.
fn check_depth_boundaries() {
    let adapter = crate::fixtures::contracts::build_syntax(
        crate::fixtures::contract::QuietKit,
        crate::domain::file_view::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
            ryo_language::CellsService,
        ),
    );
    let dotted = format!("{}'leaf' = true", "part.".repeat(82));
    let items = elements_of(&adapter, &dotted);
    assert_eq!(
        items
            .iter()
            .filter(|(kind, _)| *kind == Kind::Token(Token::DotSep))
            .count(),
        82
    );
    assert!(items.contains(&(Kind::Token(Token::LiteralString), "'leaf'".to_owned())));
    let oracle = super::fixtures::walk::walked(&dotted);
    let mut pending = vec![oracle];
    let mut dots = 0_usize;
    while let Some(node) = pending.pop() {
        if node.kind == crate::domain::syntax::types::kind_bits(Kind::Token(Token::DotSep)) {
            dots += 1;
        }
        pending.extend(node.children);
    }
    assert_eq!(dots, 82);
    let malformed = format!("{}last stray.name\nnext = 2", "part.".repeat(81));
    let recovered = elements_of(&adapter, &malformed);
    assert!(recovered.contains(&(Kind::Extra(Extra::Error), "stray".to_owned())));
    assert!(recovered.contains(&(Kind::Token(Token::UnquotedKey), "next".to_owned())));
    let nested = format!("v = {}1{}\ntail = 2", "{k=".repeat(81), "}".repeat(81));
    let tables = elements_of(&adapter, &nested);
    assert_eq!(
        tables
            .iter()
            .filter(|(kind, _)| *kind == Kind::Node(Node::InlineTable))
            .count(),
        80
    );
    assert!(tables.contains(&(Kind::Token(Token::UnquotedKey), "tail".to_owned())));
}

#[test]
fn succeeds() {
    check_depth_boundaries();
    check_source_reader();
    check(&crate::fixtures::contracts::build_syntax(
        crate::fixtures::contract::QuietKit,
        crate::domain::file_view::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
            ryo_language::CellsService,
        ),
    ));
    run(CASES, Word::Succeeds, subject);
}
