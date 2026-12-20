//! The `layout_facts` service's cases: the links between the tokens of a source, its indentation regions and its lines.
use super::interface::LayoutFactsServicePort;
use super::interface::LayoutScanServicePort as _;
use super::types::{FileLines, IndentationRegion, IndentationRegions, LinePlace, LinkIndex};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::token_links::interface::TokenLinksServicePort;
use crate::domain::token_links::interface::TokenScanServicePort;
use crate::domain::token_links::types::{LinkKind, OpenerStack, Pairing, TokenAt, TokenLink};
use crate::domain::tokens::types::Token;
use crate::fixtures as syntax_files;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::SyntaxCompleteness;
use std::cell::Cell;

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

fn subject<A>(layout: &A, links: &impl TokenLinksServicePort, source: Input) -> &'static str
where
    A: LayoutFactsServicePort,
{
    let mut shown: Vec<String> = Vec::new();
    syntax_files::with_file(source, &mut |file| {
        let mut stack = OpenerStack::default();
        let pairing = A::Scan::from((layout, &mut |link: TokenLink| {
            let (from, to) = (
                <&str>::from(crate::fixtures::contracts::nodes().written(file, link.source)),
                <&str>::from(crate::fixtures::contracts::nodes().written(file, link.target)),
            );
            shown.push(format!(
                "{} {from:?}>{to:?}",
                <&str>::from(links.link_kind(link.kind))
            ));
        }))
        .token_links(file, &mut stack);
        if pairing == Pairing::Lost {
            shown.push("pairing lost".to_owned());
        }
        let mut regions = IndentationRegions::default();
        let mut open = IndentationRegions::default();
        if layout.indent_regions(file, &mut regions, &mut open) == SyntaxCompleteness::Complete {
            shown.extend(regions.iter().map(|region| {
                format!(
                    "region {}..{}",
                    u32::from(region.span.start),
                    u32::from(region.span.end)
                )
            }));
        }
        let mut starts = FileLines::default();
        layout.line_starts(file, &mut starts);
        let last = layout.line_place(
            &starts,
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
    let links = crate::domain::token_links::factory::new(QuietKit);
    let layout = super::factory::new(crate::fixtures::contracts::nodes(), links.clone(), QuietKit);
    check(&layout);
    let scans = Cell::new(0);
    check(&super::factory::new(
        crate::fixtures::contracts::nodes(),
        ObservedScanner {
            inner: crate::domain::token_links::factory::new(QuietKit),
            scans: &scans,
            output: (),
        },
        QuietKit,
    ));
    assert_eq!(scans.get(), 2);
    cases::run(CASES, Word::Succeeds, |input| {
        Ok(subject(&layout, &links, input))
    });
}

/// Observe whole-file and indexed scans without changing their output.
struct ObservedScanner<'a, S, Out = ()> {
    output: Out,
    inner: S,
    scans: &'a Cell<usize>,
}

impl<S: TokenLinksServicePort> TokenLinksServicePort for ObservedScanner<'_, S> {
    type Recorder = S::Recorder;
    fn instruments(&self) -> &Self::Recorder {
        self.inner.instruments()
    }
    fn link_kind(&self, kind: LinkKind) -> NameText<'static> {
        self.inner.link_kind(kind)
    }

    type Scan<'a, Out: FnMut(TokenLink) + 'a>
        = ObservedScanner<'a, &'a S, &'a mut Out>
    where
        Self: 'a;
}
impl<'a, 'b, S, Out> From<(&'a ObservedScanner<'b, S>, &'a mut Out)>
    for ObservedScanner<'a, &'a S, &'a mut Out>
{
    fn from((service, output): (&'a ObservedScanner<'b, S>, &'a mut Out)) -> Self {
        Self {
            output,
            inner: &service.inner,
            scans: service.scans,
        }
    }
}
impl<S, Out> TokenScanServicePort for ObservedScanner<'_, &S, &mut Out>
where
    S: TokenLinksServicePort,
    Out: FnMut(TokenLink),
{
    fn scan(&mut self, tokens: impl Iterator<Item = TokenAt>, stack: &mut OpenerStack) -> Pairing {
        self.scans.set(self.scans.get().saturating_add(1));
        S::Scan::from((self.inner, &mut *self.output)).scan(tokens, stack)
    }
}

/// The two tokens after the module and pass statement share a single next edge.
fn check<A>(service: &A)
where
    A: LayoutFactsServicePort,
{
    let source = "pass\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = fixture.file();
    let first = Position::from(2);
    let last = Position::from(3);
    let expected = [
        TokenAt {
            id: first,
            token: Token::Name,
        },
        TokenAt {
            id: last,
            token: Token::Newline,
        },
    ];
    assert_eq!(service.tokens(&file).collect::<Vec<_>>(), expected);
    let mut stack = OpenerStack::default();
    let mut links = Vec::new();
    let edge = TokenLink {
        source: first,
        target: last,
        kind: LinkKind::Next,
    };
    assert_eq!(
        A::Scan::from((service, &mut |link| links.push(link))).token_links(&file, &mut stack),
        Pairing::Whole
    );
    assert_eq!(links, [edge]);
    let mut index = LinkIndex::default();
    let absent = Position::from(u32::MAX);
    let expected_index = LinkIndex {
        first,
        next: vec![last, absent],
        previous: vec![absent, first],
        pair: vec![absent; 2],
        around: vec![absent; 2],
        pairing: Pairing::Whole,
    };
    assert_ne!(index, expected_index);
    service.link_index(&file, &mut stack, &mut index);
    assert_eq!(index, expected_index);
    assert_eq!(
        service.links_from(&index, first).collect::<Vec<_>>(),
        [edge]
    );
    assert_eq!(service.links_to(&index, last).collect::<Vec<_>>(), [edge]);
    let mut starts = FileLines::default();
    let expected_lines = FileLines(vec![Offset::from(0), Offset::from(5)]);
    assert_ne!(starts, expected_lines);
    service.line_starts(&file, &mut starts);
    assert_eq!(starts, expected_lines);
    let place = LinePlace {
        line: Integer::from(2),
        column: Integer::from(0),
    };
    assert_eq!(
        service.line_place_near(&starts, Offset::from(5), Count::from(1)),
        place
    );
    assert_eq!(service.line_place(&starts, Offset::from(5)), place);
    let mut regions = IndentationRegions::default();
    let mut open = IndentationRegions::default();
    assert_eq!(
        service.indent_regions(&file, &mut regions, &mut open),
        SyntaxCompleteness::Complete
    );
    assert_eq!(
        regions.0,
        [IndentationRegion {
            id: Position::from(0),
            parent: Position::from(0),
            span: ByteSpan {
                start: Offset::from(0),
                end: Offset::from(5)
            },
            indentation_end: Offset::from(0)
        }]
    );
}
