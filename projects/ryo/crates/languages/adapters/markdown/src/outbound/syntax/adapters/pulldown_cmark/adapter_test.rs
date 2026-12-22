//! Verify the real Markdown parser against syntax contracts, library events and pinned mdast trees.
use super::factory;
use super::fixtures::{oracle, walk};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::ParserScratch;
use crate::domain::syntax::types;
use crate::fixtures::contract::{Cell, Leafness, OracleRows, QuietKit, RelationRows, Walked};
use crate::fixtures::contracts;
use crate::{cases, fixtures};
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use std::borrow::Cow;
use std::fs;
use std::io::Error as IoError;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Directory holding the independently generated mdast prints.
const STANDARD: &str = "standard";

/// What is read of a file.
#[derive(Clone, Copy, Debug)]
enum ShapeCheck {
    /// The walk of the library's tree, written out.
    Walk,
    /// Whether the adapter's tree is the walk's.
    Adapter,
    /// Whether the adapter's tree is the walk's, once the last piece of its first nested node is moved out of it.
    Hoisted,
}

/// What a row reads: a text whose elements are listed, a text and what the standard's reference tool printed for it, or every file
/// pinned.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// The independent event walk and deliberate tree mutations.
    Shape(&'static str, ShapeCheck),
    /// The elements of the text.
    Tree(&'static str),
    /// The nodes of the text, each with the nodes it holds, its tokens left out.
    Nesting(&'static str),
    /// A text and the `unist-util-inspect` print of the tree `mdast-util-from-markdown` gave for it: our tree projected onto mdast has
    /// the same nodes.
    Standard(&'static str, &'static str),
    /// Every relation's input, and every file of the corpus and of the suite's valid half, whose print is pinned in `standard/`.
    Pinned,
}

/// The elements the adapter read it into, in order, each as its kind; or what the comparison with the standard found.
type Value = Seen;
/// Failure marker.
type Failure = ();

/// What a case looks at.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// The kinds of the elements, in order.
    Elements(Cow<'static, str>),
    /// What differs between our tree projected onto mdast and the standard's.
    Standard(Option<Cow<'static, str>>),
    /// The pinned files whose tree differs from the standard's, by path below `tests/fixtures`, joined by newline.
    Pinned(Cow<'static, str>),
}

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_heading_holds_its_marker_and_its_text"),
        word: Word::Succeeds,
        input: || Input::Tree("## a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root section heading markup text whitespace",
        ))),
    },
    Case {
        name: CaseName("a_setext_heading_holds_its_underline"),
        word: Word::Succeeds,
        input: || Input::Tree("a\n===\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root section heading text markup",
        ))),
    },
    Case {
        name: CaseName("a_fenced_block_holds_its_fences_and_its_code"),
        word: Word::Succeeds,
        input: || Input::Tree("```rust\nfn a() {}\n```\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root code markup code-flow-value markup whitespace",
        ))),
    },
    Case {
        name: CaseName("a_link_holds_its_text_and_its_destination_as_markup"),
        word: Word::Succeeds,
        input: || Input::Tree("[a](b)\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root paragraph link markup text markup whitespace",
        ))),
    },
    Case {
        name: CaseName("nested_lists_nest"),
        word: Word::Succeeds,
        input: || Input::Tree("- a\n  - b\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root list list-item markup text whitespace list list-item markup text whitespace",
        ))),
    },
    Case {
        name: CaseName("an_alert_is_a_quote_of_its_kind"),
        word: Word::Succeeds,
        input: || Input::Tree("> [!NOTE]\n> a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root blockquote markup paragraph text whitespace",
        ))),
    },
    Case {
        name: CaseName("front_matter_is_a_node_at_the_start"),
        word: Word::Succeeds,
        input: || Input::Tree("---\ntitle: x\n---\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root yaml markup text markup whitespace",
        ))),
    },
    Case {
        name: CaseName("a_table_and_a_task"),
        word: Word::Succeeds,
        input: || Input::Tree("| a |\n|---|\n| b |\n\n- [x] c\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root table table-row markup table-cell whitespace text whitespace markup markup table-row markup table-cell whitespace text whitespace markup whitespace list list-item markup task-checked whitespace text whitespace",
        ))),
    },
    Case {
        name: CaseName("a_tree_that_is_not_mdast_s_is_a_difference"),
        word: Word::Succeeds,
        input: || Input::Standard("a\n", "root[1]\n└─0 thematicBreak\n"),
        expect: Expect::Value(Seen::Standard(Some(Cow::Borrowed(
            "/root: we have `paragraph`, mdast has `thematicBreak`",
        )))),
    },
    Case {
        name: CaseName("every_pinned_relation_corpus_and_suite_file_has_mdast_s_nodes_but_four"),
        word: Word::Succeeds,
        input: || Input::Pinned,
        expect: Expect::Value(Seen::Pinned(Cow::Borrowed(
            "corpus/ruff_CONTRIBUTING.md\nsuite/valid/link-reference-definitions/example-204.md\nsuite/valid/links/example-544.md\nsuite/valid/setext-headings/example-098.md",
        ))),
    },
    Case {
        name: CaseName("a_section_holds_its_heading_and_the_blocks_up_to_the_next_heading_as_deep"),
        word: Word::Succeeds,
        input: || Input::Nesting("# A\n\na\n\n## B\n\n- b\n\n# C\n\nc\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(section(heading paragraph section(heading list(list-item))) section(heading paragraph))",
        ))),
    },
    Case {
        name: CaseName("a_section_ends_with_the_blocks_that_hold_its_heading"),
        word: Word::Succeeds,
        input: || Input::Nesting("> # Q\n> q\n\na\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(blockquote(section(heading paragraph)) paragraph)",
        ))),
    },
    Case {
        name: CaseName("blocks_before_the_first_heading_are_the_document_s"),
        word: Word::Succeeds,
        input: || Input::Nesting("a\n\n## B\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(paragraph section(heading))",
        ))),
    },
    Case {
        name: CaseName("a_paragraph_holds_its_text_and_its_line_end"),
        word: Word::Succeeds,
        input: || Input::Tree("a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root paragraph text whitespace",
        ))),
    },
    Case {
        name: CaseName("a_heading_holds_its_marker_its_emphasis_and_its_line_end"),
        word: Word::Succeeds,
        input: || Input::Shape("# *a*\n", ShapeCheck::Walk),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root 0..6 [section 0..6 [heading 0..6 [markup 0..2 emphasis 2..5 [markup 2..3 text 3..4 markup 4..5] whitespace 5..6]]]",
        ))),
    },
    Case {
        name: CaseName("a_nested_list_nests_its_items"),
        word: Word::Succeeds,
        input: || Input::Shape("- a\n  - b\n", ShapeCheck::Walk),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root 0..10 [list 0..10 [list-item 0..10 [markup 0..2 text 2..3 whitespace 3..6 list 6..10 [list-item 6..10 [markup 6..8 text 8..9 whitespace 9..10]]]]]",
        ))),
    },
    Case {
        name: CaseName("the_adapter_has_the_shape_of_a_heading_with_emphasis"),
        word: Word::Succeeds,
        input: || Input::Shape("# *a*\n", ShapeCheck::Adapter),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed("the library's shape"))),
    },
    Case {
        name: CaseName("the_adapter_has_the_shape_of_a_nested_list"),
        word: Word::Succeeds,
        input: || Input::Shape("- a\n  - b\n", ShapeCheck::Adapter),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed("the library's shape"))),
    },
    Case {
        name: CaseName("a_piece_moved_out_of_its_emphasis_is_caught"),
        word: Word::Succeeds,
        input: || Input::Shape("# *a*\n", ShapeCheck::Hoisted),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed("not the library's shape"))),
    },
    Case {
        name: CaseName("a_piece_moved_out_of_its_nested_item_is_caught"),
        word: Word::Succeeds,
        input: || Input::Shape("- a\n  - b\n", ShapeCheck::Hoisted),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed("not the library's shape"))),
    },
];

/// The prints pinned below `standard`, each with the file it was printed for, both by path below `fixtures`, sorted.
fn pinned(standard: &Path, fixtures: &Path) -> Result<Vec<(PathBuf, PathBuf)>, IoError> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder)?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_some_and(|each| each == "mdast")
                && let Ok(below) = path.strip_prefix(standard)
            {
                let input = if below
                    .parent()
                    .is_some_and(|each| each.as_os_str().is_empty())
                {
                    Path::new("relations")
                        .join(below.file_stem().unwrap_or_default())
                        .join("input.md")
                } else {
                    below.with_extension("md")
                };
                if fixtures.join(&input).exists() {
                    found.push((below.to_path_buf(), input));
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Evaluates one `pulldown_cmark` adapter test case.
fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Input::Shape(text, reading) => shape_check(text, reading).map(Seen::Elements),
        Input::Tree(text) => {
            let shown = crate::outbound::syntax::fixtures::contract::elements_of(
                &contracts::build_syntax(
                    QuietKit,
                    contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
                ),
                text,
            )
            .iter()
            .map(|(kind, _)| <&str>::from(types::kind_name(*kind)))
            .collect::<Vec<_>>()
            .join(" ");
            Ok(Seen::Elements(Cow::Owned(shown)))
        }
        Input::Nesting(text) => {
            let elements = walked_table(text);
            Ok(Seen::Elements(Cow::Owned(oracle::nesting(
                &elements,
                Position::from(0_u32),
            ))))
        }
        Input::Standard(text, print) => {
            let found = match (oracle::projected(&walked_table(text)), walk::dumped(print)) {
                (Some(ours), Some(theirs)) => walk::differences(&ours, &theirs, ""),
                (None, _) => Some("our tree has no root".to_owned()),
                (_, None) => Some("the print does not read back".to_owned()),
            };
            Ok(Seen::Standard(found.map(Cow::Owned)))
        }
        Input::Pinned => {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let Ok(files) = pinned(&fixtures.join(STANDARD), &fixtures) else {
                return Err(());
            };
            let mut differing = Vec::new();
            for (print, input) in &files {
                let (Ok(text), Ok(printed)) = (
                    fs::read_to_string(fixtures.join(input)),
                    fs::read_to_string(fixtures.join(STANDARD).join(print)),
                ) else {
                    return Err(());
                };
                let agrees = match (
                    oracle::projected(&walked_table(&text)),
                    walk::dumped(&printed),
                ) {
                    (Some(ours), Some(theirs)) => walk::differences(&ours, &theirs, "").is_none(),
                    _ => false,
                };
                if !agrees {
                    differing.push(
                        input
                            .components()
                            .map(|part| part.as_os_str().to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                }
            }
            if files.is_empty() {
                return Err(());
            }
            Ok(Seen::Pinned(Cow::Owned(differing.join("\n"))))
        }
    }
}

/// Counts completed prefix reads on one independently selected kit.
#[derive(Clone, Default)]
struct PrefixLog(Arc<AtomicUsize>);

impl Instruments for PrefixLog {
    type Start = PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if <&str>::from(start) == "language.source.prefix" {
            let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// The parser must use its supplied reader and leave the parser kit free of prefix reads.
fn check_source_reader() {
    let plain = parse_with(crate::lib_test::wiring::source(QuietKit));
    let log = PrefixLog::default();
    let measured = parse_with(crate::lib_test::wiring::source(log.clone()));
    assert_eq!(log.0.load(Ordering::Relaxed), 1);
    assert!(usize::from(FileSummary::from(plain.as_ref()).elements) > 1);
    assert_eq!(
        FileSummary::from(plain.as_ref()).elements,
        FileSummary::from(measured.as_ref()).elements
    );
    for id in 0..u32::try_from(usize::from(FileSummary::from(plain.as_ref()).elements))
        .expect("short input")
    {
        let at = Position::from(id);
        assert_eq!(plain.kind_of(at), measured.kind_of(at));
        assert_eq!(plain.span_of(at), measured.span_of(at));
        assert_eq!(plain.parent_of(at), measured.parent_of(at));
        assert_eq!(plain.field_of(at), measured.field_of(at));
    }
}

/// Parse the same nonempty document with a separately observed parser kit.
fn parse_with(reader: impl Trees + Send + Sync + 'static) -> impl TreeRead {
    let parser = PrefixLog::default();
    let adapter = factory::new(
        parser.clone(),
        contracts::build_view(
            parser.clone(),
            ryo_provider_fixtures::dictionaries(parser.clone()),
        ),
        reader,
    );
    let mut tree = ryo_provider_fixtures::trees(parser.clone()).empty();
    let sink = TreeRead::writer(&mut tree, Count::from(64_usize));
    crate::outbound::syntax::fixtures::contract::read(
        &adapter,
        b"# Heading\n\nSome *text*.\n",
        &mut *sink,
        &mut ParserScratch::default(),
    );
    let _finished = TreeRead::finished(sink).as_ref();
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);
    tree
}

fn projects_only_requested_tokens_across_files() {
    crate::outbound::syntax::fixtures::contract::check_projection(&contracts::build_syntax(
        QuietKit,
        contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
    ));
}

#[test]
fn succeeds() {
    projects_only_requested_tokens_across_files();
    check_source_reader();
    check_literals();
    crate::outbound::syntax::fixtures::contract::check(&factory::new(
        QuietKit,
        contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
        crate::lib_test::wiring::source(QuietKit),
    ));
    crate::outbound::syntax::fixtures::contract::check(&contracts::build_syntax(
        QuietKit,
        contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
    ));
    cases::run(CASES, Word::Succeeds, subject);
}
/// The file tree the adapter walks `text` into.
fn walked_table(text: &str) -> impl TreeRead {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    {
        let builder = TreeRead::writer(&mut table, Count::from(64_usize));
        let adapter = contracts::build_syntax(
            QuietKit,
            contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
        );
        crate::outbound::syntax::fixtures::contract::read(
            &adapter,
            text.as_bytes(),
            &mut *builder,
            &mut ParserScratch::default(),
        );
        let _: &FileColumns = TreeRead::finished(builder).as_ref();
    }
    table
}

/// The piece at `at` of the adapter's table, with everything under it.
fn table_piece(elements: &impl TreeRead, at: Position) -> Walked {
    let span = Element::from((elements.as_ref(), at)).span;
    Walked {
        kind: Element::from((elements.as_ref(), at)).kind,
        leaf: if elements.form_of(at) == ElementForm::Token {
            Leafness::Token
        } else {
            Leafness::Node
        },
        start: span.start,
        end: span.end,
        children: Element::from((elements.as_ref(), at))
            .children
            .iter()
            .copied()
            .map(|each| table_piece(elements, each))
            .collect(),
    }
}

/// The adapter's tree of `text`.
fn adapter_tree(text: &str) -> Walked {
    let elements = walked_table(text);
    table_piece(&elements, Position::from(0_u32))
}

/// Moves the last piece of the deepest node holding a node out of it, to just after it: a node closed one piece early.
fn hoist(node: &mut Walked) -> bool {
    for at in 0..node.children.len() {
        let Some(child) = node.children.get_mut(at) else {
            continue;
        };
        if child.leaf == Leafness::Token {
            continue;
        }
        if hoist(child) {
            return true;
        }
        if let Some(last) = child.children.pop() {
            child.end = last.start;
            node.children.insert(at + 1, last);
            return true;
        }
    }
    false
}

/// The tree written out: each piece as its kind and bytes, the pieces under a node in brackets.
fn shown(piece: &Walked) -> String {
    let name = <&str>::from(types::kind_name(types::kind_of(piece.kind)));
    let mut text = format!(
        "{name} {}..{}",
        u32::from(piece.start),
        u32::from(piece.end)
    );
    if !piece.children.is_empty() {
        let under: Vec<String> = piece.children.iter().map(shown).collect();
        text.push_str(" [");
        text.push_str(&under.join(" "));
        text.push(']');
    }
    text
}

/// Runs one walk-shape comparison case.
fn shape_check(text: &str, reading: ShapeCheck) -> Result<Cow<'static, str>, Failure> {
    let library = walk::walked(text);
    let ours = match reading {
        ShapeCheck::Walk => return Ok(Cow::Owned(shown(&library))),
        ShapeCheck::Adapter => adapter_tree(text),
        ShapeCheck::Hoisted => {
            let mut tree = adapter_tree(text);
            if !hoist(&mut tree) {
                return Err(());
            }
            tree
        }
    };
    Ok(Cow::Borrowed(if ours == library {
        "the library's shape"
    } else {
        "not the library's shape"
    }))
}

/// The source and the observed values independently determine the oracle result.
fn check_literals() {
    let text = include_str!("../../../../../tests/fixtures/relations/string_literal/input.md");
    let expected = fixtures::stated_relations()
        .into_iter()
        .find(|item| item.relation == Relation::StringLiteral)
        .expect("typed code rows");
    let mut rows = OracleRows(vec![RelationRows {
        relation: expected.relation,
        rows: expected.rows,
    }]);
    let clean = Vec::<String>::new();
    assert_eq!(oracle::oracle(text, &rows), clean);
    assert_ne!(oracle::oracle("`different`", &rows), clean);
    assert_ne!(oracle::oracle(text, &OracleRows(Vec::new())), clean);
    let value = rows
        .0
        .first_mut()
        .and_then(|item| item.rows.first_mut())
        .and_then(|row| row.get_mut(2))
        .expect("literal value");
    *value = Cell::Name("altered".to_owned());
    assert_ne!(oracle::oracle(text, &rows), clean);
}
