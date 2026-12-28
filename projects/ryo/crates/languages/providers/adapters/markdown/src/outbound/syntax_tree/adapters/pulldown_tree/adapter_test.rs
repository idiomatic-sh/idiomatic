//! Contract and unit proofs for `SyntaxTreePulldownTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};

#[derive(Default)]
struct NoopConsumer {
    visited: usize,
}

struct NoopWalk<'a, T>(&'a mut NoopConsumer, &'a T);

impl<'a, T> From<(&'a mut NoopConsumer, &'a T)> for NoopWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NoopConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for NoopConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NoopWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let _facts = self.1.node(root);
        self.0.visited += 1_usize;
        Ok(())
    }
}

fn open_outbound<P>(
    adapter: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut consumer = NoopConsumer::default();
    let status = {
        let mut session = P::Session::from((adapter, &mut consumer, &mut storage));
        session.open_tree(file, source)?
    };
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

type Input = (&'static str, &'static [u8]);
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_markdown_document"),
        word: Word::Succeeds,
        input: || ("doc.md", b"# Hello\n"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_markdown"),
        word: Word::Refuses,
        input: || ("bad.md", &[0xff_u8, 0xfe_u8]),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

fn measure_link_definitions(count: usize) -> (usize, usize) {
    use super::passes::parse;
    use super::schemas;
    use super::types::{MdSource, NodeLink, SourceLen};
    use crate::domain::nodes::types::Node;
    use core::fmt::Write as _;
    use ryo_language::Offset;

    let mut src = String::with_capacity(count * 32_usize);
    for idx in 0_usize..count {
        writeln!(
            src,
            "Paragraph {idx} [r{idx}].\n\n[r{idx}]: https://example.com/{idx}\n"
        )
        .expect("format markdown");
    }
    let full_len = schemas::validate_source_len(src.len()).expect("valid len");
    let mut storage = super::adapter::empty_storage();
    let _absent = parse::parse_document(
        &mut storage,
        MdSource(&src),
        SourceLen(full_len),
        Offset::from(0_u32),
    );

    let mut prev_start = Offset::from(0_u32);
    let mut def_count = 0_usize;
    let mut link = storage
        .nodes
        .first()
        .map_or(NodeLink::None, |root| root.first_child);
    while let NodeLink::Node(node) = link {
        let rec = storage.nodes[usize::try_from(node.0).expect("node idx")];
        assert!(
            rec.span.start >= prev_start,
            "root children must remain sorted by span.start"
        );
        prev_start = rec.span.start;
        if rec.kind == Node::LinkDefinition {
            def_count += 1_usize;
        }
        link = rec.next_sibling;
    }
    (storage.link_def_steps, def_count)
}

#[test]
fn link_definition_insertion_scales_linearly() {
    let (steps_128, defs_128) = measure_link_definitions(128_usize);
    let (steps_512, defs_512) = measure_link_definitions(512_usize);
    assert_eq!(defs_128, 128_usize);
    assert_eq!(defs_512, 512_usize);
    // Monotonic merge visits each existing root child at most once across all N definitions.
    assert!(
        steps_128 <= 512_usize,
        "expected O(N) root child steps for N=128, got {steps_128}"
    );
    assert!(
        steps_512 <= 2_048_usize,
        "expected O(N) root child steps for N=512, got {steps_512}"
    );
    assert!(
        steps_512 <= steps_128.saturating_mul(5_usize).max(1_usize),
        "4x more link definitions must scale linearly: 128 -> {steps_128}, 512 -> {steps_512}"
    );
}

fn measure_blank_line_ownership(count: usize) -> (usize, usize, usize) {
    use super::passes::{parse, tokens};
    use super::schemas;
    use super::types::{MdSource, SourceLen};
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::types::{self as syntax_types, Kind};
    use crate::domain::tokens::types::Token;
    use core::fmt::Write as _;
    use ryo_language::Offset;

    let mut src = String::with_capacity(count * 24_usize + 128_usize);
    for idx in 0_usize..count {
        writeln!(src, "Paragraph {idx}.\n").expect("format paragraph");
    }
    src.push_str("> quoted line 1\n>\n> quoted line 2\n\n- item 1\n\n  item 1 cont\n");
    let full_len = schemas::validate_source_len(src.len()).expect("valid len");
    let mut storage = super::adapter::empty_storage();
    let _absent = parse::parse_document(
        &mut storage,
        MdSource(&src),
        SourceLen(full_len),
        Offset::from(0_u32),
    );
    let lazy = tokens::collect_tokens(
        &storage.nodes,
        &storage.verbatim_spans,
        MdSource(&src),
        Offset::from(0_u32),
    );
    let blank_bits = syntax_types::kind_bits(Kind::Token(Token::BlankLine));
    let mut root_blanks = 0_usize;
    let mut container_blanks = 0_usize;
    for (node, range) in storage.nodes.iter().zip(lazy.ranges.iter()) {
        let start = usize::try_from(range.start.0).expect("tok start");
        let end = usize::try_from(range.end.0).expect("tok end");
        let blanks = lazy.tokens[start..end]
            .iter()
            .filter(|tok| tok.kind == blank_bits)
            .count();
        if node.kind == Node::Document {
            root_blanks += blanks;
        } else {
            container_blanks += blanks;
        }
    }
    (lazy.blank_line_steps, root_blanks, container_blanks)
}

#[test]
fn blank_line_ownership_scales_linearly() {
    let (steps_128, root_128, nested_128) = measure_blank_line_ownership(128_usize);
    let (steps_512, root_512, nested_512) = measure_blank_line_ownership(512_usize);
    assert_eq!(root_128, 129_usize);
    assert_eq!(root_512, 513_usize);
    assert_eq!(
        nested_128, 1_usize,
        "list item owns its internal blank line"
    );
    assert_eq!(
        nested_512, 1_usize,
        "list item owns its internal blank line"
    );
    assert!(
        steps_128 <= 512_usize,
        "expected O(N) blank-line ownership steps for N=128, got {steps_128}"
    );
    assert!(
        steps_512 <= 2_048_usize,
        "expected O(N) blank-line ownership steps for N=512, got {steps_512}"
    );
    assert!(
        steps_512 <= steps_128.saturating_mul(5_usize).max(1_usize),
        "4x more paragraphs + blank lines must scale linearly: 128 -> {steps_128}, 512 -> {steps_512}"
    );
}
