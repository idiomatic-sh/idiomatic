//! The `layout_facts` service's cases: the links between the tokens of a source, its indentation regions and its lines.

use super::interface::LayoutFacts as _;
use super::service::LayoutFactsService;
use super::types::FileLines;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::token_links::interface::TokenLinks as _;
use crate::domain::token_links::service::TokenLinksService;

use crate::domain::token_links::types::Pairing;
use crate::fixtures::syntax_files::with_file;
use ryo_language::{Offset, SyntaxCompleteness};

/// A source.
type Input = &'static str;
/// The links of the source, its regions and the place of its last byte, joined by `|`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bracket_pair_matches_and_encloses_its_tokens"),
        word: Word::Succeeds,
        input: || "f(a)\n",
        expect: Expect::Value(
            "next-token \"f\">\"(\"|next-token \"(\">\"a\"|enclosing-delimiter \"a\">\"(\"|next-token \"a\">\")\"|matching-delimiter \"(\">\")\"|next-token \")\">\"\\n\"|region 0..5|ends at 2:0",
        ),
    },
    Case {
        name: CaseName("an_indented_block_is_a_region_of_the_module_s"),
        word: Word::Succeeds,
        input: || "if a:\n    b\n",
        expect: Expect::Value(
            "next-token \"if\">\"a\"|next-token \"a\">\":\"|next-token \":\">\"\\n\"|next-token \"\\n\">\"    \"|next-token \"    \">\"b\"|next-token \"b\">\"\\n\"|next-token \"\\n\">\"\"|region 0..12|region 6..12|ends at 3:0",
        ),
    },
    Case {
        name: CaseName("a_bracket_left_open_loses_the_pairing"),
        word: Word::Succeeds,
        input: || "f(a\n",
        expect: Expect::Value(
            "next-token \"f\">\"(\"|next-token \"(\">\"a\"|enclosing-delimiter \"a\">\"(\"|next-token \"a\">\"\\n\"|enclosing-delimiter \"\\n\">\"(\"|pairing lost|region 0..4|ends at 2:0",
        ),
    },
];

fn subject(source: Input) -> &'static str {
    let mut shown: Vec<String> = Vec::new();
    with_file(source, &mut |file| {
        let mut stack = Vec::new();
        let pairing = LayoutFactsService::new(NodeService, crate::fixtures::contract::QuietKit)
            .token_links(file, &mut stack, &mut |link| {
                let (from, to) = (
                    <&str>::from(NodeService.written(file, link.source)),
                    <&str>::from(NodeService.written(file, link.target)),
                );
                shown.push(format!(
                    "{} {from:?}>{to:?}",
                    <&str>::from(TokenLinksService.link_kind(link.kind))
                ));
            });
        if pairing == Pairing::Lost {
            shown.push("pairing lost".to_owned());
        }
        let mut regions = Vec::new();
        let mut open = Vec::new();
        if LayoutFactsService::new(NodeService, crate::fixtures::contract::QuietKit).indent_regions(
            file,
            &mut regions,
            &mut open,
        ) == SyntaxCompleteness::Complete
        {
            shown.extend(regions.iter().map(|region| {
                format!(
                    "region {}..{}",
                    u32::from(region.span.start),
                    u32::from(region.span.end)
                )
            }));
        }
        let mut lines = FileLines::default();
        LayoutFactsService::new(NodeService, crate::fixtures::contract::QuietKit)
            .line_starts(file, &mut lines);
        let last = LayoutFactsService::new(NodeService, crate::fixtures::contract::QuietKit)
            .line_place(
                &lines,
                Offset::from(u32::try_from(source.len()).unwrap_or(u32::MAX)),
            );
        shown.push(format!(
            "ends at {}:{}",
            i64::from(last.line),
            i64::from(last.column)
        ));
    });
    Box::leak(shown.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
