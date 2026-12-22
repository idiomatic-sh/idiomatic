//! The `cssparser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.
use super::constants::{POINT_SHEET_INTO, SOFT_CAP_PARSE_ITEMS};
use super::fixtures::oracle;
use super::fixtures::oracle::Shape;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::buffers::interface::BuffersServicePort as _;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{CssScratch, WorkerScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use std::panic::{self, AssertUnwindSafe};

use ryo_language::Count;
use ryo_language::DiagnosticRows;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::SourcePath;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as _;
use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Independent tinycss2 dumps, relative to the crate root.
const STANDARD: &str = "tests/fixtures/standard";

/// Inline CSS, a comparison with a supplied tinycss2 tree, or a directory of pinned trees.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// The elements of the text.
    Tree(&'static str),
    /// Inline CSS and the tinycss2 dump to compare it with.
    Text(&'static str, &'static str),
    /// Every relation's input, and every file of the corpus and of the suite, whose tree is pinned in `standard/`.
    Standard(&'static str),
}

/// Expected values borrow the case literals. Observed values own their strings.
type Value = Seen<'static>;
/// The failing fixture path and the reason it could not be read.
type Failure = String;

/// What a case looks at.
#[derive(Debug, PartialEq, Eq)]
enum Seen<'a> {
    /// The kinds of the elements, in order.
    Elements(Cow<'a, str>),
    /// The first difference between the trees, if any.
    Difference(Option<Cow<'a, str>>),
    /// The pinned files whose tree differs from the standard's.
    Pinned(Cow<'a, [Cow<'a, str>]>),
}

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_byte_order_mark_preserves_comments_inside_and_outside_the_rule"),
        word: Word::Succeeds,
        input: || Input::Tree("\u{feff}/*outer*/a{/*inner*/}"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet byte-order-mark comment qualified-rule ident-token {-token comment }-token",
        ))),
    },
    Case {
        name: CaseName("a_rule_holds_its_prelude_and_its_declarations"),
        word: Word::Succeeds,
        input: || Input::Tree("a { color: red; }"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet qualified-rule ident-token whitespace-token {-token whitespace-token declaration ident-token colon-token whitespace-token ident-token semicolon-token whitespace-token }-token",
        ))),
    },
    Case {
        name: CaseName("an_import_is_an_at_rule_whose_prelude_is_its_url"),
        word: Word::Succeeds,
        input: || Input::Tree("@import url(\"a.css\") screen;"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet at-rule at-keyword-token whitespace-token function function-token string-token )-token whitespace-token ident-token semicolon-token",
        ))),
    },
    Case {
        name: CaseName("important_is_two_tokens_of_the_declaration"),
        word: Word::Succeeds,
        input: || Input::Tree(".a { color: red !important }"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet qualified-rule delim-token ident-token whitespace-token {-token whitespace-token declaration ident-token colon-token whitespace-token ident-token whitespace-token delim-token ident-token whitespace-token }-token",
        ))),
    },
    Case {
        name: CaseName("a_conditional_rule_holds_rules"),
        word: Word::Succeeds,
        input: || Input::Tree("@media screen { a {} }"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet at-rule at-keyword-token whitespace-token ident-token whitespace-token {-token whitespace-token qualified-rule ident-token whitespace-token {-token }-token whitespace-token }-token",
        ))),
    },
    Case {
        name: CaseName("a_declaration_holding_a_block_is_a_nested_rule"),
        word: Word::Succeeds,
        input: || Input::Tree(".a { b:hover {} }"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet qualified-rule delim-token ident-token whitespace-token {-token whitespace-token qualified-rule ident-token colon-token ident-token whitespace-token {-token }-token whitespace-token }-token",
        ))),
    },
    Case {
        name: CaseName("an_unknown_at_rule_holds_component_values"),
        word: Word::Succeeds,
        input: || Input::Tree("@foo { bar }"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet at-rule at-keyword-token whitespace-token {-token whitespace-token ident-token whitespace-token }-token",
        ))),
    },
    Case {
        name: CaseName("a_rule_without_a_block_is_still_in_the_tree"),
        word: Word::Succeeds,
        input: || Input::Tree("foo 4"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet qualified-rule ident-token whitespace-token number-token",
        ))),
    },
    Case {
        name: CaseName("a_byte_order_mark_is_a_token_of_its_own"),
        word: Word::Succeeds,
        input: || Input::Tree("\u{feff}a{}"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet byte-order-mark qualified-rule ident-token {-token }-token",
        ))),
    },
    Case {
        name: CaseName("an_attribute_matcher_is_two_delim_tokens_in_a_simple_block"),
        word: Word::Succeeds,
        input: || Input::Tree("[a~=b]{}"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "stylesheet qualified-rule simple-block [-token ident-token delim-token delim-token ident-token ]-token {-token }-token",
        ))),
    },
    Case {
        name: CaseName("a_tree_that_is_not_the_standard_s_is_a_difference"),
        word: Word::Succeeds,
        input: || {
            Input::Text(
                "a { color: red }",
                "stylesheet\n  at-rule media\n    block\n",
            )
        },
        expect: Expect::Value(Seen::Difference(Some(Cow::Borrowed(
            "/stylesheet[0]: we have `qualified-rule`, the standard has `at-rule`",
        )))),
    },
    Case {
        name: CaseName("every_pinned_relation_corpus_and_suite_file_has_the_standard_s_tree"),
        word: Word::Succeeds,
        input: || Input::Standard(STANDARD),
        // The one exception: `@foo; @charset 4 {}`. An `@charset` that is not the first rule is refused by the library, which recovers
        // from it and keeps its tokens without a node, where tinycss2 keeps the at-rule.
        expect: Expect::Value(Seen::Pinned(Cow::Borrowed(&[Cow::Borrowed(
            "suite/invalid/stylesheet/05.css",
        )]))),
    },
];

/// The text of the element at `at`.
fn text_at<'a>(elements: &FileColumns, text: &'a str, at: Position) -> &'a str {
    let span = Element::from((elements, at)).span;
    let from = usize::try_from(u32::from(span.start)).unwrap_or(0);
    let to = usize::try_from(u32::from(span.end)).unwrap_or(0);
    text.get(from..to).unwrap_or_default()
}

/// Drops the `@charset` rule that is the first rule, from its at-keyword to its `;` or the `}` of its block.
fn skip_charset(elements: &FileColumns, text: &str, kids: &mut Vec<Position>) {
    let of = |position: &Position| syntax_types::kind_of(Element::from((elements, *position)).kind);
    let mut words = kids.iter().copied().filter(|each| {
        !matches!(
            of(each),
            Kind::Token(Token::Whitespace) | Kind::Extra(Extra::Comment | Extra::ByteOrderMark)
        )
    });
    if let Some(first) = words.next()
        && of(&first) == Kind::Token(Token::AtKeyword)
        && text_at(elements, text, first).eq_ignore_ascii_case("@charset")
        && let Some(last) =
            words.find(|each| matches!(of(each), Kind::Token(Token::Semicolon | Token::RightCurly)))
    {
        kids.retain(|each| *each < first || *each > last);
    }
}

/// Projects one node of our `FileColumns` into the standard's `Shape` representation.
fn project(elements: &FileColumns, text: &str, at: Position, out: &mut Vec<Shape>) {
    let kind = syntax_types::kind_of(Element::from((elements, at)).kind);
    let node = match kind {
        Kind::Token(Token::Whitespace) | Kind::Extra(Extra::Comment | Extra::ByteOrderMark) => {
            return;
        }
        Kind::Token(Token::RightParenthesis | Token::RightSquare | Token::RightCurly) => {
            out.push(oracle::shape("error", Vec::new()));
            return;
        }
        Kind::Node(node) => node,
        Kind::Token(_) | Kind::Extra(_) => {
            out.push(oracle::shape(
                <&str>::from(syntax_types::kind_name(kind)),
                Vec::new(),
            ));
            return;
        }
    };
    let mut kids: Vec<Position> = Element::from((elements, at)).children.to_vec();
    let of = |position: &Position| syntax_types::kind_of(Element::from((elements, *position)).kind);
    let closer = match (node, kids.first().map(of)) {
        (Node::Function, _) => Some(Token::RightParenthesis),
        (Node::SimpleBlock, Some(Kind::Token(Token::LeftCurly))) => Some(Token::RightCurly),
        (Node::SimpleBlock, Some(Kind::Token(Token::LeftSquare))) => Some(Token::RightSquare),
        (Node::SimpleBlock, Some(Kind::Token(Token::LeftParenthesis | Token::Function))) => {
            Some(Token::RightParenthesis)
        }
        (
            Node::Stylesheet
            | Node::QualifiedRule
            | Node::AtRule
            | Node::Declaration
            | Node::SimpleBlock,
            _,
        ) => None,
    };
    let mut important = false;
    match node {
        Node::Stylesheet => {
            skip_charset(elements, text, &mut kids);
            kids.retain(|each| {
                !matches!(
                    of(each),
                    Kind::Token(Token::Cdo | Token::Cdc | Token::Semicolon)
                )
            });
        }
        Node::QualifiedRule | Node::AtRule => {
            if node == Node::QualifiedRule
                && !kids
                    .iter()
                    .any(|each| of(each) == Kind::Token(Token::LeftCurly))
            {
                out.push(oracle::shape("error", Vec::new()));
                return;
            }
            kids.retain(|each| {
                !matches!(of(each), Kind::Token(Token::Semicolon | Token::RightCurly))
            });
        }
        Node::Declaration => {
            let words: Vec<&Position> = kids
                .iter()
                .filter(|each| {
                    !matches!(
                        of(each),
                        Kind::Token(Token::Whitespace) | Kind::Extra(Extra::Comment)
                    )
                })
                .collect();
            if let [.., bang, word] = words.as_slice()
                && of(bang) == Kind::Token(Token::Delim)
                && text_at(elements, text, **bang) == "!"
                && of(word) == Kind::Token(Token::Ident)
                && text_at(elements, text, **word).eq_ignore_ascii_case("important")
            {
                let from = **bang;
                kids.retain(|each| *each < from);
                important = true;
            }
        }
        Node::Function | Node::SimpleBlock => {
            if let (Some(last), Some(closer_token)) = (kids.last(), closer)
                && of(last) == Kind::Token(closer_token)
            {
                let _: Option<Position> = kids.pop();
            }
        }
    }
    let mut children = Vec::new();
    for each in kids {
        project(elements, text, each, &mut children);
    }
    if important {
        children.push(oracle::shape("important", Vec::new()));
    }
    out.push(oracle::shape(
        <&str>::from(syntax_types::kind_name(kind)),
        children,
    ));
}

/// Our tree of `text` in the standard's terms.
fn projected(text: &str) -> Option<Shape> {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let parser = crate::fixtures::contracts::syntax();
    let mut scratch = parser.scratch();
    let builder = TreeRead::writer(&mut table, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &parser,
        &mut *builder,
        &crate::outbound::syntax::fixtures::contract::request(
            text.as_bytes(),
            SourcePath::from("a.css"),
        ),
        &mut scratch,
    );
    let mut out = Vec::new();
    project(
        TreeRead::finished(builder).as_ref(),
        text,
        Position::from(0_u32),
        &mut out,
    );
    out.pop()
}

/// Compare an adapter tree with the independent dump, reporting the first mismatch.
fn first_difference(text: &str, print: &str) -> Option<String> {
    match (projected(text), oracle::dumped(print)) {
        (Some(ours), Some(theirs)) => oracle::differences(&ours, &theirs, ""),
        (None, Some(_) | None) => Some("our tree has no root".to_owned()),
        (Some(_), None) => Some("the print does not read back".to_owned()),
    }
}

/// Runs one cssparser adapter test case.
fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Input::Tree(text) => {
            let shown = crate::outbound::syntax::fixtures::contract::elements_of(
                QuietKit,
                &crate::fixtures::contracts::syntax(),
                text,
            )
            .iter()
            .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)))
            .collect::<Vec<_>>()
            .join(" ");
            Ok(Seen::Elements(Cow::Owned(shown)))
        }
        Input::Text(text, print) => Ok(Seen::Difference(
            first_difference(text, print).map(Cow::Owned),
        )),
        Input::Standard(directory) => {
            let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
            compare_standard(&standard)
        }
    }
}

/// Compare every dump in the pinned directory with the corresponding source.
fn compare_standard(standard: &Path) -> Result<Value, Failure> {
    let fixtures = standard
        .parent()
        .ok_or_else(|| format!("no fixture root for {}", standard.display()))?;
    let found = oracle::pinned(standard)?;
    if found.is_empty() {
        return Err(format!("no .tree files under {}", standard.display()));
    }
    let mut differing = Vec::new();
    for (print, input) in found {
        let source = fixtures.join(&input);
        let dump = standard.join(&print);
        let text = std::fs::read_to_string(&source).map_err(|error| {
            format!(
                "cannot read {} for {} ({error})",
                source.display(),
                dump.display()
            )
        })?;
        let printed = std::fs::read_to_string(&dump).map_err(|error| {
            format!(
                "cannot read {} for {} ({error})",
                dump.display(),
                source.display()
            )
        })?;
        if first_difference(&text, &printed).is_some() {
            differing.push(Cow::Owned(
                input
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            ));
        }
    }
    Ok(Seen::Pinned(Cow::Owned(differing)))
}

/// An unreadable pair must not disappear from the independent comparison.
fn check_incomplete_standard() {
    let root = tempfile::tempdir().expect("a temporary fixture root");
    let standard = root.path().join("standard");
    let listing = compare_standard(&standard).expect_err("missing standard directory");
    assert!(
        listing.contains(&standard.display().to_string()),
        "{listing}"
    );
    std::fs::create_dir_all(&standard).expect("create the standard directory");
    let empty = compare_standard(&standard).expect_err("an empty reference set");
    assert!(empty.contains("no .tree files"), "{empty}");

    let dump = standard.join("orphan.tree");
    let source = root
        .path()
        .join("relations")
        .join("orphan")
        .join("input.css");
    std::fs::write(&dump, [0xff]).expect("write a non-UTF-8 dump");
    let missing = compare_standard(&standard).expect_err("tree without its source");
    assert!(missing.contains(&source.display().to_string()), "{missing}");
    assert!(missing.contains(&dump.display().to_string()), "{missing}");

    std::fs::create_dir_all(source.parent().expect("source directory")).expect("create fixture");
    std::fs::write(&source, "a {}").expect("write source");
    let invalid = compare_standard(&standard).expect_err("unreadable reference");
    assert!(invalid.contains(&dump.display().to_string()), "{invalid}");
    assert!(invalid.contains(&source.display().to_string()), "{invalid}");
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
    let source = ".café { color: red; }";
    let view = crate::fixtures::contracts::view(
        parser.clone(),
        ryo_provider_fixtures::dictionaries(parser.clone()),
    );
    let tokens = crate::domain::tokens::factory::new(parser.clone());
    let targets = crate::fixtures::contracts::targets(parser.clone(), view.clone(), tokens.clone());
    let plain = super::factory::new(
        parser.clone(),
        wiring::source(QuietKit),
        view.clone(),
        targets.clone(),
        tokens.clone(),
    );
    let expected =
        crate::outbound::syntax::fixtures::contract::elements_of(parser.clone(), &plain, source);
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);

    let measured = super::factory::new(
        parser.clone(),
        wiring::source(reader.clone()),
        view,
        targets,
        tokens,
    );
    let actual =
        crate::outbound::syntax::fixtures::contract::elements_of(parser.clone(), &measured, source);
    assert_eq!(actual, expected);
    let names: Vec<_> = actual
        .iter()
        .filter_map(|(kind, text)| (*kind == Kind::Token(Token::Ident)).then_some(text.as_str()))
        .collect();
    assert_eq!(names, ["café", "color", "red"]);
    assert_eq!(reader.0.load(Ordering::Relaxed), 1);
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);
}

/// Verify diagnostics, tree structure, field roles, and scratch reuse on mixed malformed input:
/// BOM + nested-block error + rule-body recovery + stylesheet recovery + at-rule after recovery + non-UTF-8 tail.
fn check_mixed_malformed_projection() {
    let mut source = Vec::new();
    source.extend_from_slice("\u{feff}".as_bytes());
    let bracket_offset = source.len() + "a { width: calc(1px ".len();
    source.extend_from_slice(b"a { width: calc(1px ]); bad; }\n");
    let bad_offset = source.len() - "bad; }\n".len();
    let charset_offset = source.len();
    source.extend_from_slice(b"@charset \"utf-8\";\n");
    let media_offset = source.len();
    source.extend_from_slice(b"@media screen { b { color: red !important; } }\n");
    let tail_offset = source.len();
    source.extend_from_slice(&[0xff, 0xfe]);

    let parser = crate::fixtures::contracts::syntax();
    let mut scratch = parser.scratch();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mixed_writer = TreeRead::writer(&mut tree, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &parser,
        &mut *mixed_writer,
        &crate::outbound::syntax::fixtures::contract::request(&source, SourcePath::from("mix.css")),
        &mut scratch,
    );
    let table = TreeRead::finished(mixed_writer).as_ref();
    assert_eq!(
        FileSummary::from(table).acceptance,
        SyntaxAcceptance::Rejected
    );
    let diagnostics: Vec<(usize, usize, String)> = DiagnosticRows::from(table)
        .map(|diag| {
            (
                usize::try_from(u32::from(diag.start)).unwrap_or(0),
                usize::try_from(u32::from(diag.end)).unwrap_or(0),
                <&str>::from(diag.message).to_owned(),
            )
        })
        .collect();
    assert_eq!(
        diagnostics,
        vec![
            (
                bracket_offset,
                bracket_offset + 1,
                super::constants::UNMATCHED_BRACKET.to_owned(),
            ),
            (
                bad_offset,
                bad_offset + "bad;".len(),
                "unexpected end of input".to_owned(),
            ),
            (
                charset_offset,
                charset_offset + "@charset \"utf-8\"".len(),
                "invalid @ rule encountered".to_owned(),
            ),
            (
                tail_offset,
                source.len(),
                super::constants::NOT_UTF8.to_owned(),
            ),
        ]
    );
    assert_mixed_elements(table, &source, media_offset, tail_offset);

    // Reusing the same scratch on clean input must leave no residual diagnostics or state.
    let clean_writer = TreeRead::writer(&mut tree, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &parser,
        &mut *clean_writer,
        &crate::outbound::syntax::fixtures::contract::request(
            b"a { color: blue; }",
            SourcePath::from("clean.css"),
        ),
        &mut scratch,
    );
    let clean = FileSummary::from(TreeRead::finished(clean_writer).as_ref());
    assert_eq!(clean.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(usize::from(clean.errors), 0);
}

/// Asserts BOM, recovered at-rule, declaration field roles, and non-UTF-8 error token spans.
fn assert_mixed_elements(
    table: &FileColumns,
    source: &[u8],
    media_offset: usize,
    tail_offset: usize,
) {
    let count = u32::try_from(usize::from(FileSummary::from(table).elements)).unwrap_or(0);
    let elements: Vec<(Kind, FieldCode, usize, usize)> = (0..count)
        .map(|idx| {
            let elem = Element::from((table, Position::from(idx)));
            (
                syntax_types::kind_of(elem.kind),
                elem.field,
                usize::try_from(u32::from(elem.span.start)).unwrap_or(0),
                usize::try_from(u32::from(elem.span.end)).unwrap_or(0),
            )
        })
        .collect();
    assert!(elements.iter().any(|(kind, _, start, end)| {
        *kind == Kind::Extra(Extra::ByteOrderMark) && *start == 0 && *end == 3
    }));
    assert!(
        elements
            .iter()
            .any(|(kind, _, start, _)| *kind == Kind::Node(Node::AtRule) && *start == media_offset)
    );
    assert!(elements.iter().any(|(kind, _, start, end)| {
        *kind == Kind::Extra(Extra::Error) && *start == tail_offset && *end == source.len()
    }));
    for (field, spelled) in [
        (Field::Name, b"color".as_slice()),
        (Field::Value, b"red".as_slice()),
        (Field::Important, b"important".as_slice()),
    ] {
        assert!(elements.iter().any(|(kind, code, start, end)| {
            *kind == Kind::Token(Token::Ident)
                && *code == FieldCode::from(field)
                && source.get(*start..*end) == Some(spelled)
        }));
    }
}

fn projects_only_requested_tokens_across_files() {
    crate::outbound::syntax::fixtures::contract::check_projection(
        &crate::fixtures::contracts::syntax(),
    );
}

#[test]
fn succeeds() {
    interrupted_large_read_releases_lexemes();

    projects_only_requested_tokens_across_files();
    check_incomplete_standard();
    check_source_reader();
    check_mixed_malformed_projection();
    crate::outbound::syntax::fixtures::contract::check(&crate::fixtures::contracts::syntax());
    cases::run(CASES, Word::Succeeds, subject);
}

/// Stop inside the parser after the large lexical capture, before normal cleanup.
#[derive(Clone, Copy)]
struct Interrupt;

impl Instruments for Interrupt {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        point
    }
    fn leave(&self, start: PointName, _counts: &[MeasurementCount]) {
        if start == PointName::from(POINT_SHEET_INTO) {
            panic::panic_any(start);
        }
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

fn interrupted_large_read_releases_lexemes() {
    let view =
        crate::fixtures::contracts::view(Interrupt, ryo_provider_fixtures::dictionaries(Interrupt));
    let tokens = crate::domain::tokens::factory::new(Interrupt);
    let targets = crate::fixtures::contracts::targets(Interrupt, view.clone(), tokens.clone());
    let adapter = super::factory::new(Interrupt, wiring::source(QuietKit), view, targets, tokens);
    let input = "a{x:f(y)}".repeat(SOFT_CAP_PARSE_ITEMS);
    let request = crate::outbound::syntax::fixtures::contract::request(
        input.as_bytes(),
        SourcePath::from("large.css"),
    );
    let mut buffers = crate::domain::buffers::factory::new(
        QuietKit,
        WorkerScratch {
            parser: adapter.scratch(),
            view: CssScratch::default(),
        },
    );
    let mut tree = ryo_provider_fixtures::trees(QuietKit).empty();
    let writer = tree.writer(Count::from(256_usize));
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        crate::outbound::syntax::fixtures::contract::read(
            &adapter,
            writer,
            &request,
            &mut buffers.state().parser,
        );
    }));
    assert!(result.expect_err("interrupted capture").is::<PointName>());
    buffers.reset_after_file();
    let lexemes = &buffers.state().parser.adapter.lexemes;
    assert_eq!(lexemes, &[]);
    assert!(lexemes.capacity() <= SOFT_CAP_PARSE_ITEMS);
}
