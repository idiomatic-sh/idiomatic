//! The `cssparser` adapter of the syntax port: the port's contract rows run through it, then the cases specific to it.

use super::fixtures::projection::{differences, dumped, projected};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind_name;
use crate::outbound::syntax::fixtures::contract::{check, elements_of};
use std::path::{Path, PathBuf};

/// What a row reads: CSS text whose elements are listed, a file and the tree the standard's tool printed for it, or every file
/// whose tree is pinned.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// The elements of the text.
    Tree(&'static str),
    /// A file and what tinycss2 printed for it: our tree has the standard's nodes and tokens.
    Standard(&'static str, &'static str),
    /// Every relation's input, and every file of the corpus and of the suite, whose tree is pinned in `standard/`.
    Pinned,
    /// Check the adapter maps writer diagnostics to rejection.
    Diagnosed,
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = Seen;
/// Failure marker for unreadable fixture files.
type Failure = ();

/// What a case looks at.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// The kinds of the elements, in order.
    Elements(&'static str),
    /// The first place our tree differs from the standard's; nothing when it does not.
    Standard(Option<&'static str>),
    /// The pinned files whose tree differs from the standard's.
    Pinned(&'static [&'static str]),
    /// Number of writer diagnostics on a rejected tree.
    Diagnosed(usize),
}

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("writer_diagnostics_reject_the_stylesheet"),
        word: Word::Succeeds,
        input: || Given::Diagnosed,
        expect: Expect::Value(Seen::Diagnosed(1)),
    },
    Case {
        name: CaseName("a_byte_order_mark_preserves_comments_inside_and_outside_the_rule"),
        word: Word::Succeeds,
        input: || Given::Tree("\u{feff}/*outer*/a{/*inner*/}"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet byte-order-mark comment qualified-rule ident-token {-token comment }-token",
        )),
    },
    Case {
        name: CaseName("a_rule_holds_its_prelude_and_its_declarations"),
        word: Word::Succeeds,
        input: || Given::Tree("a { color: red; }"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet qualified-rule ident-token whitespace-token {-token whitespace-token declaration ident-token colon-token whitespace-token ident-token semicolon-token whitespace-token }-token",
        )),
    },
    Case {
        name: CaseName("an_import_is_an_at_rule_whose_prelude_is_its_url"),
        word: Word::Succeeds,
        input: || Given::Tree("@import url(\"a.css\") screen;"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet at-rule at-keyword-token whitespace-token function function-token string-token )-token whitespace-token ident-token semicolon-token",
        )),
    },
    Case {
        name: CaseName("important_is_two_tokens_of_the_declaration"),
        word: Word::Succeeds,
        input: || Given::Tree(".a { color: red !important }"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet qualified-rule delim-token ident-token whitespace-token {-token whitespace-token declaration ident-token colon-token whitespace-token ident-token whitespace-token delim-token ident-token whitespace-token }-token",
        )),
    },
    Case {
        name: CaseName("a_conditional_rule_holds_rules"),
        word: Word::Succeeds,
        input: || Given::Tree("@media screen { a {} }"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet at-rule at-keyword-token whitespace-token ident-token whitespace-token {-token whitespace-token qualified-rule ident-token whitespace-token {-token }-token whitespace-token }-token",
        )),
    },
    Case {
        name: CaseName("a_declaration_holding_a_block_is_a_nested_rule"),
        word: Word::Succeeds,
        input: || Given::Tree(".a { b:hover {} }"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet qualified-rule delim-token ident-token whitespace-token {-token whitespace-token qualified-rule ident-token colon-token ident-token whitespace-token {-token }-token whitespace-token }-token",
        )),
    },
    Case {
        name: CaseName("an_unknown_at_rule_holds_component_values"),
        word: Word::Succeeds,
        input: || Given::Tree("@foo { bar }"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet at-rule at-keyword-token whitespace-token {-token whitespace-token ident-token whitespace-token }-token",
        )),
    },
    Case {
        name: CaseName("a_rule_without_a_block_is_still_in_the_tree"),
        word: Word::Succeeds,
        input: || Given::Tree("foo 4"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet qualified-rule ident-token whitespace-token number-token",
        )),
    },
    Case {
        name: CaseName("a_byte_order_mark_is_a_token_of_its_own"),
        word: Word::Succeeds,
        input: || Given::Tree("\u{feff}a{}"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet byte-order-mark qualified-rule ident-token {-token }-token",
        )),
    },
    Case {
        name: CaseName("an_attribute_matcher_is_two_delim_tokens_in_a_simple_block"),
        word: Word::Succeeds,
        input: || Given::Tree("[a~=b]{}"),
        expect: Expect::Value(Seen::Elements(
            "stylesheet qualified-rule simple-block [-token ident-token delim-token delim-token ident-token ]-token {-token }-token",
        )),
    },
    Case {
        name: CaseName("a_tree_that_is_not_the_standard_s_is_a_difference"),
        word: Word::Succeeds,
        input: || {
            Given::Standard(
                "a { color: red }",
                "stylesheet\n  at-rule media\n    block\n",
            )
        },
        expect: Expect::Value(Seen::Standard(Some(
            "/stylesheet[0]: we have `qualified-rule`, the standard has `at-rule`",
        ))),
    },
    Case {
        name: CaseName("every_pinned_relation_corpus_and_suite_file_has_the_standard_s_tree"),
        word: Word::Succeeds,
        input: || Given::Pinned,
        // The one exception: `@foo; @charset 4 {}`. An `@charset` that is not the first rule is refused by the library, which recovers
        // from it and keeps its tokens without a node, where tinycss2 keeps the at-rule.
        expect: Expect::Value(Seen::Pinned(&["suite/invalid/stylesheet/05.css"])),
    },
];

/// The trees pinned below `standard`, each with the file it was printed for, sorted.
fn pinned(standard: &Path, fixtures: &Path) -> Result<Vec<(PathBuf, PathBuf)>, std::io::Error> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let item = entry?;
            let path = item.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_some_and(|each| each == "tree")
                && let Ok(below) = path.strip_prefix(standard)
            {
                let input = if below
                    .parent()
                    .is_some_and(|each| each.as_os_str().is_empty())
                {
                    Path::new("relations")
                        .join(below.file_stem().unwrap_or_default())
                        .join("input.css")
                } else {
                    below.with_extension("css")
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

/// Whether our tree of `text` is the standard's `print`.
fn agrees(text: &str, print: &str) -> bool {
    match (projected(text), dumped(print)) {
        (Some(ours), Some(theirs)) => differences(&ours, &theirs, "").is_none(),
        (None, Some(_) | None) | (Some(_), None) => false,
    }
}

/// Runs one cssparser adapter test case.
fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Given::Diagnosed => Ok(Seen::Diagnosed(rejected_diagnostics())),
        Given::Tree(text) => {
            let shown = elements_of(&crate::fixtures::contracts::walk().ports.syntax, text)
                .iter()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)))
                .collect::<Vec<_>>()
                .join(" ");
            Ok(Seen::Elements(Box::leak(shown.into_boxed_str())))
        }
        Given::Standard(text, print) => {
            let found = match (projected(text), dumped(print)) {
                (Some(ours), Some(theirs)) => differences(&ours, &theirs, ""),
                (None, Some(_) | None) => Some("our tree has no root".to_owned()),
                (Some(_), None) => Some("the print does not read back".to_owned()),
            };
            Ok(Seen::Standard(
                found.map(|each| &*Box::leak(each.into_boxed_str())),
            ))
        }
        Given::Pinned => {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let found = pinned(&fixtures.join("standard"), &fixtures).map_err(|_err| ())?;
            if found.is_empty() {
                return Err(());
            }
            let mut differing = Vec::new();
            for (print, input) in found {
                let (Ok(text), Ok(printed)) = (
                    std::fs::read_to_string(fixtures.join(&input)),
                    std::fs::read_to_string(fixtures.join("standard").join(&print)),
                ) else {
                    return Err(());
                };
                if !agrees(&text, &printed) {
                    differing.push(&*Box::leak(
                        input
                            .components()
                            .map(|part| part.as_os_str().to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/")
                            .into_boxed_str(),
                    ));
                }
            }
            Ok(Seen::Pinned(Box::leak(differing.into_boxed_slice())))
        }
    }
}

#[test]
fn succeeds() {
    check(&crate::fixtures::contracts::walk().ports.syntax);
    run(CASES, Word::Succeeds, subject);
}

/// A writer that diagnoses otherwise valid input to distinguish the injected writer.
struct DiagnosingSheet<G>(G);

impl<G: crate::domain::syntax::interface::Declarations>
    super::writer::service::WriteSheet<crate::fixtures::contract::QuietKit> for DiagnosingSheet<G>
{
    fn sheet_into(
        &self,
        builder: &mut ryo_language::FileTreeWriter<'_, crate::fixtures::contract::QuietKit>,
        text: crate::outbound::syntax::types::SyntaxSource<'_>,
        at: ryo_language::SourcePath<'_>,
        scratch: &mut crate::domain::file_view::types::CssScratch,
    ) -> ryo_language::Count {
        use crate::domain::nodes::types::Node;
        use crate::domain::syntax::{service::kind_bits, types::Kind};
        use ryo_language::{Offset, TreeWrite as _};
        assert_eq!(at, ryo_language::SourcePath::from("a.css"));
        assert_eq!(text.0, b"a {}");
        assert_eq!(scratch.buffers.open.len(), 0);
        let start = Offset::from(0_u32);
        let end = Offset::from(4_u32);
        builder.enter_node(
            kind_bits(Kind::Node(Node::Stylesheet)),
            self.0.field_bits(crate::domain::syntax::types::Field::None),
            start,
        );
        builder.diagnose(start, end, "selected writer".into());
        builder.leave_node(end);
        ryo_language::Count::from(1_usize)
    }
}

/// Return the diagnostics retained by the adapter when its writer rejects a stylesheet.
fn rejected_diagnostics() -> usize {
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{SyntaxAcceptance, TreeText as _};
    let walk = crate::walk_with(
        QuietKit,
        ryo_language::TargetsService,
        ryo_language::SourceTextService::owned(QuietKit),
        crate::SyntaxService::new(QuietKit),
        |kit, _, _, _, grammar| {
            crate::outbound::syntax::factory::cssparser(kit, DiagnosingSheet(grammar))
        },
    );
    crate::outbound::syntax::fixtures::contract::with_table(&walk.ports.syntax, "a {}", |tree| {
        assert_eq!(tree.acceptance_of(), SyntaxAcceptance::Rejected);
        usize::from(tree.syntax_error_count())
    })
}
