//! The `pulldown_cmark` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.

use super::fixtures::projection::{nesting, projected, walked_table};
use super::fixtures::walk::{differences, dumped};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::kind_name;
use crate::outbound::syntax::fixtures::contract::{check, elements_of};
use ryo_language::Position;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// What a row reads: a text whose elements are listed, a text and what the standard's reference tool printed for it, or every file
/// pinned.
#[derive(Clone, Copy, Debug)]
enum Given {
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

/// Markdown text, or what is compared with the standard.
type Input = Given;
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
        input: || Given::Tree("## a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root section heading markup text whitespace",
        ))),
    },
    Case {
        name: CaseName("a_setext_heading_holds_its_underline"),
        word: Word::Succeeds,
        input: || Given::Tree("a\n===\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root section heading text markup",
        ))),
    },
    Case {
        name: CaseName("a_fenced_block_holds_its_fences_and_its_code"),
        word: Word::Succeeds,
        input: || Given::Tree("```rust\nfn a() {}\n```\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root code markup code-flow-value markup whitespace",
        ))),
    },
    Case {
        name: CaseName("a_link_holds_its_text_and_its_destination_as_markup"),
        word: Word::Succeeds,
        input: || Given::Tree("[a](b)\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root paragraph link markup text markup whitespace",
        ))),
    },
    Case {
        name: CaseName("nested_lists_nest"),
        word: Word::Succeeds,
        input: || Given::Tree("- a\n  - b\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root list list-item markup text whitespace list list-item markup text whitespace",
        ))),
    },
    Case {
        name: CaseName("an_alert_is_a_quote_of_its_kind"),
        word: Word::Succeeds,
        input: || Given::Tree("> [!NOTE]\n> a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root blockquote markup paragraph text whitespace",
        ))),
    },
    Case {
        name: CaseName("front_matter_is_a_node_at_the_start"),
        word: Word::Succeeds,
        input: || Given::Tree("---\ntitle: x\n---\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root yaml markup text markup whitespace",
        ))),
    },
    Case {
        name: CaseName("a_table_and_a_task"),
        word: Word::Succeeds,
        input: || Given::Tree("| a |\n|---|\n| b |\n\n- [x] c\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root table table-row markup table-cell whitespace text whitespace markup markup table-row markup table-cell whitespace text whitespace markup whitespace list list-item markup task-checked whitespace text whitespace",
        ))),
    },
    Case {
        name: CaseName("a_tree_that_is_not_mdast_s_is_a_difference"),
        word: Word::Succeeds,
        input: || Given::Standard("a\n", "root[1]\n└─0 thematicBreak\n"),
        expect: Expect::Value(Seen::Standard(Some(Cow::Borrowed(
            "/root: we have `paragraph`, mdast has `thematicBreak`",
        )))),
    },
    Case {
        name: CaseName("every_pinned_relation_corpus_and_suite_file_has_mdast_s_nodes_but_four"),
        word: Word::Succeeds,
        input: || Given::Pinned,
        expect: Expect::Value(Seen::Pinned(Cow::Borrowed(
            "corpus/ruff_CONTRIBUTING.md\nsuite/valid/link-reference-definitions/example-204.md\nsuite/valid/links/example-544.md\nsuite/valid/setext-headings/example-098.md",
        ))),
    },
    Case {
        name: CaseName("a_section_holds_its_heading_and_the_blocks_up_to_the_next_heading_as_deep"),
        word: Word::Succeeds,
        input: || Given::Nesting("# A\n\na\n\n## B\n\n- b\n\n# C\n\nc\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(section(heading paragraph section(heading list(list-item))) section(heading paragraph))",
        ))),
    },
    Case {
        name: CaseName("a_section_ends_with_the_blocks_that_hold_its_heading"),
        word: Word::Succeeds,
        input: || Given::Nesting("> # Q\n> q\n\na\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(blockquote(section(heading paragraph)) paragraph)",
        ))),
    },
    Case {
        name: CaseName("blocks_before_the_first_heading_are_the_document_s"),
        word: Word::Succeeds,
        input: || Given::Nesting("a\n\n## B\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root(paragraph section(heading))",
        ))),
    },
    Case {
        name: CaseName("a_paragraph_holds_its_text_and_its_line_end"),
        word: Word::Succeeds,
        input: || Given::Tree("a\n"),
        expect: Expect::Value(Seen::Elements(Cow::Borrowed(
            "root paragraph text whitespace",
        ))),
    },
];

/// The prints pinned below `standard`, each with the file it was printed for, both by path below `fixtures`, sorted.
fn pinned(standard: &Path, fixtures: &Path) -> Result<Vec<(PathBuf, PathBuf)>, std::io::Error> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder)?;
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
        Given::Tree(text) => {
            let shown = elements_of(
                &crate::fixtures::contracts::build_syntax(
                    crate::fixtures::contract::QuietKit,
                    crate::fixtures::contracts::build_view(
                        crate::fixtures::contract::QuietKit,
                        ryo_language::testing::dictionaries::factory::new(
                            crate::fixtures::contract::QuietKit,
                        ),
                    ),
                ),
                text,
            )
            .iter()
            .map(|(kind, _)| <&str>::from(kind_name(*kind)))
            .collect::<Vec<_>>()
            .join(" ");
            Ok(Seen::Elements(Cow::Owned(shown)))
        }
        Given::Nesting(text) => {
            let elements = walked_table(text);
            Ok(Seen::Elements(Cow::Owned(nesting(
                &elements,
                Position::from(0_u32),
            ))))
        }
        Given::Standard(text, print) => {
            let found = match (projected(text), dumped(print)) {
                (Some(ours), Some(theirs)) => differences(&ours, &theirs, ""),
                (None, _) => Some("our tree has no root".to_owned()),
                (_, None) => Some("the print does not read back".to_owned()),
            };
            Ok(Seen::Standard(found.map(Cow::Owned)))
        }
        Given::Pinned => {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let Ok(files) = pinned(&fixtures.join("standard"), &fixtures) else {
                return Err(());
            };
            let mut differing = Vec::new();
            for (print, input) in &files {
                let (Ok(text), Ok(printed)) = (
                    std::fs::read_to_string(fixtures.join(input)),
                    std::fs::read_to_string(fixtures.join("standard").join(print)),
                ) else {
                    return Err(());
                };
                let agrees = match (projected(&text), dumped(&printed)) {
                    (Some(ours), Some(theirs)) => differences(&ours, &theirs, "").is_none(),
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
    use ryo_language::{LosslessTreesService, SourceTextService, TreeRead as _};

    let plain = parse_with(LosslessTreesService);
    let log = PrefixLog::default();
    let measured = parse_with(SourceTextService::owned(log.clone()));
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

/// Parse the same nonempty document with a separately observed parser kit.
fn parse_with(
    reader: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl ryo_language::TreeRead {
    use crate::domain::file_view::types::ParserScratch;
    use crate::outbound::syntax::fixtures::contract::read;
    use ryo_language::{Count, FileTrees as _};

    let parser = PrefixLog::default();
    let adapter = super::factory::new(
        parser.clone(),
        crate::fixtures::contracts::build_view(
            parser.clone(),
            ryo_language::testing::dictionaries::factory::new(parser.clone()),
        ),
        reader,
    );
    let mut tree = ryo_language::testing::trees::factory::new(parser.clone()).empty();
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    read(
        &adapter,
        b"# Heading\n\nSome *text*.\n",
        &mut *sink,
        &mut ParserScratch::default(),
    );
    let _finished = ryo_language::TreeRead::finished(sink).as_ref();
    assert_eq!(parser.0.load(Ordering::Relaxed), 0);
    tree
}

#[test]
fn succeeds() {
    check_source_reader();
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::build_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
        ),
        ryo_language::LosslessTreesService,
    ));
    check(&crate::fixtures::contracts::build_syntax(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::build_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
        ),
    ));
    run(CASES, Word::Succeeds, subject);
}
