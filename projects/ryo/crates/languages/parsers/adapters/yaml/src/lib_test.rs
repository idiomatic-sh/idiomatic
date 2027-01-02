//! Contract invariant proofs, 128 KiB stack probes (depths 250 & 1,000), and YAML 1.2 unit tests.

use crate::syntax;
use crate::{
    BlockChomp, BlockStyle, Field, IndentColumn, LexToken, NodeFlagEntry, NodeFlagState, NodeFlags,
    NodeKind, ParseSummary, RETAIN_COMMENT_CAP, RETAIN_NODE_CAP, RETAIN_PARSE_FRAME_CAP, Storage,
    TokenState,
};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::parser::interface_test;
use ryo_parser::parser::types::SessionContext;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NodeIndex, SOURCE_OFFSET_ZERO};
use ryo_parser::tree::types::{
    BufferCapacity, FlatNode, LeafClass, NodeCount, ParsedTree, ParserSource, SourceSpan,
};
use ryo_parser::tree::types_test as tree_types_test;
use ryo_parser::verification::schema::STACK_PROBE_BYTES;
use ryo_parser::verification::types::ParserContractSamples;
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::types::{Control, Interest};
use ryo_parser::walk::types_test as walk_types_test;
use std::thread::Builder as ThreadBuilder;

struct YamlTestParser;

struct YamlTestSession<'a, V> {
    storage: &'a mut Storage,
    validator: &'a V,
}

impl<'a, V> From<(&'a YamlTestParser, SessionContext<'a, Storage, V>)> for YamlTestSession<'a, V> {
    fn from((_parser, context): (&'a YamlTestParser, SessionContext<'a, Storage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

impl ParserServicePort for YamlTestParser {
    type Kind = NodeKind;
    type Field = Field;
    type Storage = Storage;
    type Extra = ParseSummary;
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = YamlTestSession<'a, V>;

    fn storage(&self) -> Self::Storage {
        Storage::empty()
    }
}

impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<NodeKind, Field, ParseSummary>
    for YamlTestSession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
        let parsed = self.storage.parse(source)?;
        if let Err(inv) = self.validator.validate_flat_tree(parsed.tree, source) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let extra = parsed.extra;
        if let Err(inv) = self.validator.validate_monotonic_spans(
            source,
            self.storage.comment_spans().iter().map(|comment| SourceSpan {
                start: comment.start,
                end: comment.end,
            }),
        ) {
            self.storage.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }
        let tree = self.storage.tree();
        Ok(ParsedTree { tree, extra })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.storage.retained_capacity()
    }

    fn reset_storage(&mut self) {
        self.storage.reset_storage();
    }
}

fn parse_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
    let parsed = storage.parse(source)?;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_flat_tree(parsed.tree, source) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let extra = parsed.extra;
    if let Err(inv) = ReferenceFlatTreeValidator.validate_monotonic_spans(
        source,
        storage.comment_spans().iter().map(|comment| SourceSpan {
            start: comment.start,
            end: comment.end,
        }),
    ) {
        storage.reset_storage();
        return Err(ParseError::InvalidTree(inv));
    }
    let tree = storage.tree();
    Ok(ParsedTree { tree, extra })
}

struct AuditVisitor<'a> {
    yaml: &'a str,
    flags: &'a [NodeFlagEntry],
    entered: usize,
    left: usize,
    directives: Vec<(NodeKind, &'a str)>,
    doc_flags: Vec<NodeFlags>,
    escapes: usize,
}

impl VisitorServicePort<NodeKind, Field> for AuditVisitor<'_> {
    type Error = ();

    fn interest(&self, _kind: NodeKind) -> Interest {
        Interest::Visit
    }

    fn enter(
        &mut self,
        index: NodeIndex,
        node: FlatNode<NodeKind, Field>,
    ) -> Result<Control, Self::Error> {
        self.entered += 1_usize;
        if node.kind == NodeKind::Document {
            self.doc_flags
                .push(syntax::lookup_node_flag(self.flags, index));
        }
        Ok(Control::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: NodeKind,
    ) -> Result<Control, Self::Error> {
        Ok(Control::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        node: FlatNode<NodeKind, Field>,
    ) -> Result<(), Self::Error> {
        let start = usize::try_from(u32::from(node.start)).expect("start");
        let end = usize::try_from(u32::from(node.end)).expect("end");
        let slice = self.yaml.get(start..end).expect("valid UTF-8 slice");
        if matches!(
            node.kind,
            NodeKind::YamlVersion
                | NodeKind::TagHandle
                | NodeKind::TagPrefix
                | NodeKind::DirectiveName
                | NodeKind::DirectiveParameter
        ) {
            self.directives.push((node.kind, slice));
        }
        if node.kind == NodeKind::EscapeSequence {
            self.escapes += 1_usize;
        }
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.left += 1_usize;
    }
}

fn build_deep_flow_seq(depth: usize) -> String {
    format!("{}leaf{}\n", "[".repeat(depth), "]".repeat(depth))
}

fn build_deep_unclosed_flow_seq(depth: usize) -> String {
    format!("{}leaf\n", "[".repeat(depth))
}

fn build_deep_flow_map(depth: usize) -> String {
    format!("{}1{}\n", "{a: ".repeat(depth), "}".repeat(depth))
}

fn build_deep_json_map(depth: usize) -> String {
    format!("{}1{}\n", "{\"a\":".repeat(depth), "}".repeat(depth))
}

fn build_deep_block_seq(depth: usize) -> String {
    format!("{}leaf\n", "- ".repeat(depth))
}

fn build_deep_block_map(depth: usize) -> String {
    let mut out = String::with_capacity(depth * (depth / 2_usize + 4_usize));
    for level in 0_usize..depth {
        for _ in 0_usize..level {
            out.push(' ');
        }
        out.push_str("k:\n");
    }
    for _ in 0_usize..depth {
        out.push(' ');
    }
    out.push_str("leaf\n");
    out
}

fn run_on_128k_stack(name: &'static str, work: impl FnOnce() + Send + 'static) {
    let handle = ThreadBuilder::new()
        .name(name.to_owned())
        .stack_size(STACK_PROBE_BYTES)
        .spawn(work)
        .expect("spawn 128 KiB stack thread");
    handle
        .join()
        .expect("128 KiB stack thread must not overflow");
}

#[test]
fn parser_satisfies_shared_contract_invariants() {
    assert_eq!(
        size_of::<FlatNode<NodeKind, Field>>(),
        16_usize,
        "FlatNode<NodeKind, Field> must stay compact at 16 bytes"
    );

    let deep_valid_250 = build_deep_flow_seq(250_usize);
    let deep_valid_1000 = build_deep_flow_seq(1_000_usize);
    let deep_unclosed_250 = build_deep_unclosed_flow_seq(250_usize);
    let deep_unclosed_1000 = build_deep_unclosed_flow_seq(1_000_usize);
    let huge_valid_sample = "- item: 1 # oversized line\n".repeat(RETAIN_NODE_CAP / 3_usize);

    let valid_samples = [
        ParserSource::from(""),
        ParserSource::from("\u{FEFF}ok: true\n"),
        ParserSource::from(
            "%YAML 1.2\n%TAG !e! tag:example.com,2000:app/\n---\na: 1\n---\nb: 2\n...\n",
        ),
        ParserSource::from(
            "plain: hello\nint: 0x10\noct: 0o77\nflt: .inf\nnullv: ~\nboolv: true\n",
        ),
        ParserSource::from(
            "dq: \"hi\\n\\u0041\\U0001F680\"\nsq: 'it''s'\nblk: >2-\n    indented\n  normal\n",
        ),
        ParserSource::from(
            "flow: [1, {a: [2, 3]}, {lone}]\ncomplex:\n  ? [x, y]\n  : &anc !tag val\n  ref: *anc\n",
        ),
        ParserSource::from("utf8: \"café 🚀 日本語\"\n# trailing comment 🚀\n"),
    ];
    let malformed_samples = [
        ParserSource::from("["),
        ParserSource::from("{"),
        ParserSource::from("a: [1, 2}\n"),
        ParserSource::from("a: \"unterminated\n"),
        ParserSource::from("a: 'unterminated\n"),
        ParserSource::from("a: \"bad\\q\"\n"),
        ParserSource::from("a: \"🚀unterminated"),
        ParserSource::from("%YAML 1.2\na: 1\n"),
        ParserSource::from("a:\n\t- bad_tab_indent\n"),
        ParserSource::from("a: |0\n  bad\n"),
    ];

    let samples = ParserContractSamples {
        valid_samples: &valid_samples,
        malformed_samples: &malformed_samples,
        deep_valid_250: ParserSource::from(deep_valid_250.as_str()),
        deep_valid_1000: ParserSource::from(deep_valid_1000.as_str()),
        deep_unclosed_250: ParserSource::from(deep_unclosed_250.as_str()),
        deep_unclosed_1000: ParserSource::from(deep_unclosed_1000.as_str()),
        huge_valid_sample: ParserSource::from(huge_valid_sample.as_str()),
        small_valid_sample: ParserSource::from("ok: true\n"),
        max_retained_capacity: Storage::retained_elements_cap(),
    };

    let outcome = std::thread::scope(|scope| {
        ThreadBuilder::new()
            .stack_size(STACK_PROBE_BYTES)
            .spawn_scoped(scope, || {
                interface_test::check_parser_invariants(&YamlTestParser, &samples)
            })
            .expect("spawn 128 KiB stack probe")
            .join()
            .expect("128 KiB stack probe must not panic")
    });
    outcome.expect("YAML parser contract invariants hold");
}

#[test]
fn deep_nesting_all_yaml_shapes_run_on_128_kib_stack() {
    run_on_128k_stack("ryo-parser-yaml-128k-all-shapes", || {
        let mut storage = Storage::empty();

        for depth in [250_usize, 1_000_usize] {
            for sample in [
                build_deep_flow_seq(depth),
                build_deep_flow_map(depth),
                build_deep_json_map(depth),
                build_deep_block_seq(depth),
                build_deep_block_map(depth),
            ] {
                let src = ParserSource::from(sample.as_str());
                let parsed = parse_validated(&mut storage, src).expect("deep valid YAML must parse");
                tree_types_test::validate_flat_tree(parsed.tree, src)
                    .expect("deep valid YAML tree invariants");
                assert!(parsed.tree.nodes.len() > depth * 2_usize);
            }

            for bad in [
                build_deep_unclosed_flow_seq(depth),
                format!("{}leaf\n", "{a: ".repeat(depth)),
            ] {
                let src = ParserSource::from(bad.as_str());
                let err = parse_validated(&mut storage, src)
                    .expect_err("deep unclosed YAML must reject");
                assert!(matches!(err, ParseError::Syntax { .. }));
            }
        }

        storage.reset_storage();
        assert!(storage.retained_capacity() <= Storage::retained_elements_cap());
    });
}

#[test]
fn directives_bom_block_scalars_comments_and_walker_match_yaml_1_2() {
    let yaml = concat!(
        "\u{FEFF}",
        "%YAML 1.2\n",
        "%TAG !e! tag:example.com,2000:app/\n",
        "%CUSTOM p1 p2\n",
        "---\n",
        "# top comment\n",
        "msg: >2-\n",
        "    indented\n",
        "  normal\n",
        "esc: \"hi\\n\"\n",
        "sq: 'it''s'\n",
        "...\n",
    );
    let mut storage = Storage::empty();
    let src = ParserSource::from(yaml);
    {
        let parsed = parse_validated(&mut storage, src).expect("parse full YAML fixture");
        assert_eq!(parsed.extra.block_scalar_count, NodeCount::from(1_usize));
        assert_eq!(parsed.extra.comment_count, NodeCount::from(1_usize));
    }

    let view = storage.view();
    let root = view.tree.nodes[0];
    assert_eq!(root.kind, NodeKind::Stream);
    assert_eq!(root.start, SOURCE_OFFSET_ZERO);
    assert_eq!(
        usize::try_from(u32::from(root.end)).expect("offset"),
        yaml.len()
    );

    assert_eq!(view.block_scalars.len(), 1_usize);
    let blk = view.block_scalars[0];
    assert_eq!(blk.style, BlockStyle::Folded);
    assert_eq!(blk.chomp, BlockChomp::Strip);
    assert_eq!(blk.content_indent, IndentColumn::from(2_u32));

    assert_eq!(view.comment_spans.len(), 1_usize);
    let cspan = view.comment_spans[0];
    let c_start = usize::try_from(u32::from(cspan.start)).expect("start");
    let c_end = usize::try_from(u32::from(cspan.end)).expect("end");
    assert_eq!(yaml.get(c_start..c_end), Some("# top comment"));

    let mut visitor = AuditVisitor {
        yaml,
        flags: view.node_flags,
        entered: 0_usize,
        left: 0_usize,
        directives: Vec::new(),
        doc_flags: Vec::new(),
        escapes: 0_usize,
    };
    walk_types_test::walk_flat_tree(view.tree, &mut visitor).expect("iterative walk succeeds");
    assert_eq!(visitor.entered, visitor.left);
    assert_eq!(visitor.doc_flags, vec![NodeFlags::DocHasBoth]);
    assert_eq!(visitor.escapes, 2_usize);
    assert_eq!(
        visitor.directives,
        vec![
            (NodeKind::YamlVersion, "1.2"),
            (NodeKind::TagHandle, "!e!"),
            (NodeKind::TagPrefix, "tag:example.com,2000:app/"),
            (NodeKind::DirectiveName, "%CUSTOM"),
            (NodeKind::DirectiveParameter, "p1"),
            (NodeKind::DirectiveParameter, "p2"),
        ]
    );
    assert_eq!(NodeKind::StringScalar.leaf_class(), LeafClass::Leaf);
    assert_eq!(NodeKind::BlockMapping.leaf_class(), LeafClass::Branch);
    assert_eq!(
        view.present_tokens.contains(LexToken::DocStart),
        TokenState::Present
    );
    assert_eq!(
        view.present_tokens.contains(LexToken::DocEnd),
        TokenState::Present
    );
    assert_eq!(
        view.present_tokens.contains(LexToken::Greater),
        TokenState::Present
    );
    assert_eq!(
        view.present_tokens.contains(LexToken::Comma),
        TokenState::Absent
    );
}

#[test]
fn parse_frames_shrink_before_walk_and_count_toward_retained_capacity() {
    let mut storage = Storage::empty();
    let deep = build_deep_flow_seq(RETAIN_PARSE_FRAME_CAP.saturating_mul(4_usize));
    {
        let _parsed = parse_validated(&mut storage, ParserSource::from(deep.as_str()))
            .expect("deep sequence parses");
    }
    assert!(
        storage.state.parse_frames.capacity() <= RETAIN_PARSE_FRAME_CAP,
        "parse_frames must shrink back to RETAIN_PARSE_FRAME_CAP before lending ParsedTree"
    );
    let cap_before = usize::from(storage.retained_capacity());
    storage.state.parse_frames.reserve_exact(1_024_usize);
    let cap_after = usize::from(storage.retained_capacity());
    assert!(
        cap_after > cap_before,
        "retained_capacity must account for parse_frames capacity (NP-23)"
    );
    storage.reset_storage();
    assert!(storage.state.parse_frames.capacity() <= RETAIN_PARSE_FRAME_CAP);
    assert!(storage.retained_capacity() <= Storage::retained_elements_cap());
}

#[test]
fn oversized_comment_stream_shrinks_back_to_bounded_cap() {
    let mut storage = Storage::empty();
    let many_comments = "- item: 1 # comment\n".repeat(RETAIN_COMMENT_CAP.saturating_mul(2_usize));
    {
        let parsed = parse_validated(&mut storage, ParserSource::from(many_comments.as_str()))
            .expect("many comments parse");
        assert!(usize::from(parsed.extra.comment_count) > RETAIN_COMMENT_CAP);
    }
    storage.reset_storage();
    assert!(storage.retained_capacity() <= Storage::retained_elements_cap());
}

fn assert_scalar_flag_parity(kind: NodeKind, raw: &str, flags: NodeFlags) -> usize {
    match kind {
        NodeKind::PlainScalar | NodeKind::StringScalar => {
            let has_break = raw.as_bytes().contains(&b'\n') || raw.as_bytes().contains(&b'\r');
            let expected = if has_break {
                NodeFlags::Multiline
            } else {
                NodeFlags::Plain
            };
            assert_eq!(flags, expected, "plain scalar flag mismatch for {raw:?}");
            1_usize
        }
        NodeKind::BooleanScalar
        | NodeKind::NullScalar
        | NodeKind::IntegerScalar
        | NodeKind::FloatScalar => {
            assert!(
                !raw.as_bytes().contains(&b'\n') && !raw.as_bytes().contains(&b'\r'),
                "typed scalar must never contain line breaks: {raw:?}"
            );
            assert_eq!(flags, NodeFlags::Plain);
            1_usize
        }
        NodeKind::DoubleQuoteScalar => {
            let body = raw
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .expect("double quotes");
            let has_break = body.as_bytes().contains(&b'\n') || body.as_bytes().contains(&b'\r');
            let has_esc = body.as_bytes().contains(&b'\\');
            let expected = match (has_esc, has_break) {
                (true, true) => NodeFlags::EscapedAndMultiline,
                (true, false) => NodeFlags::Escaped,
                (false, true) => NodeFlags::Multiline,
                (false, false) => NodeFlags::Plain,
            };
            assert_eq!(flags, expected, "double-quoted flag mismatch for {raw:?}");
            1_usize
        }
        NodeKind::SingleQuoteScalar => {
            let body = raw
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .expect("single quotes");
            let has_break = body.as_bytes().contains(&b'\n') || body.as_bytes().contains(&b'\r');
            let has_esc = body.as_bytes().contains(&b'\'');
            let expected = match (has_esc, has_break) {
                (true, true) => NodeFlags::EscapedAndMultiline,
                (true, false) => NodeFlags::Escaped,
                (false, true) => NodeFlags::Multiline,
                (false, false) => NodeFlags::Plain,
            };
            assert_eq!(flags, expected, "single-quoted flag mismatch for {raw:?}");
            1_usize
        }
        NodeKind::Stream
        | NodeKind::Document
        | NodeKind::BlockValue
        | NodeKind::FlowValue
        | NodeKind::BlockMapping
        | NodeKind::BlockMappingPair
        | NodeKind::BlockSequence
        | NodeKind::BlockSequenceItem
        | NodeKind::BlockScalar
        | NodeKind::FlowMapping
        | NodeKind::FlowPair
        | NodeKind::FlowSequence
        | NodeKind::EscapeSequence
        | NodeKind::Alias
        | NodeKind::AliasName
        | NodeKind::Anchor
        | NodeKind::AnchorName
        | NodeKind::Tag
        | NodeKind::YamlDirective
        | NodeKind::YamlVersion
        | NodeKind::TagDirective
        | NodeKind::TagHandle
        | NodeKind::TagPrefix
        | NodeKind::ReservedDirective
        | NodeKind::DirectiveName
        | NodeKind::DirectiveParameter => 0_usize,
    }
}

#[test]
fn scalar_flags_and_flag_bits_match_raw_breaks_and_escapes_exhaustively() {
    let yaml = concat!(
        "---\n",
        "single_plain: hello world\n",
        "multi_plain_lf: line1\n  line2\n",
        "multi_plain_cr: line1\r  line2\r",
        "multi_plain_crlf: line1\r\n  line2\r\n",
        "flow_plain: [one, two\n  three, four\r  five, six\r\n  seven]\n",
        "typed_bool: true\n",
        "typed_null: null\n",
        "typed_int: 42\n",
        "typed_float: 3.14\n",
        "dq_empty: \"\"\n",
        "dq_plain: \"simple ascii and café\"\n",
        "dq_esc: \"tab\\tnewline\\nuni\\u0041\"\n",
        "dq_lf: \"first\n  second\"\n",
        "dq_cr: \"first\r  second\"\n",
        "dq_crlf: \"first\r\n  second\"\n",
        "dq_esc_lf: \"a\\nb\n  c\"\n",
        "dq_cont_lf: \"a\\\n  b\"\n",
        "dq_cont_cr: \"a\\\r  b\"\n",
        "dq_cont_crlf: \"a\\\r\n  b\"\n",
        "sq_empty: ''\n",
        "sq_plain: 'simple single quoted'\n",
        "sq_esc: 'it''s ok'\n",
        "sq_lf: 'line1\n  line2'\n",
        "sq_cr: 'line1\r  line2'\n",
        "sq_crlf: 'line1\r\n  line2'\n",
        "sq_esc_lf: 'it''s\n  multiline'\n",
        "blk_lit: |\n  literal\n  line\n",
        "...\n",
    );
    let mut storage = Storage::empty();
    {
        let _parsed = parse_validated(&mut storage, ParserSource::from(yaml))
            .expect("exhaustive scalar fixture must parse");
    }
    let view = storage.view();
    let mut checked_scalars = 0_usize;
    for (raw_idx, &flat) in view.tree.nodes.iter().enumerate() {
        let idx = NodeIndex::try_from(u32::try_from(raw_idx).expect("u32")).expect("node idx");
        let flags = syntax::lookup_node_flag(view.node_flags, idx);
        let bit = syntax::has_node_flag(view.node_flag_bits, idx);
        let expected_bit = if flags == NodeFlags::Plain {
            NodeFlagState::Plain
        } else {
            NodeFlagState::Flagged
        };
        assert_eq!(bit, expected_bit, "flag bit mismatch at node {raw_idx}");
        let lo = usize::try_from(u32::from(flat.start)).expect("start");
        let hi = usize::try_from(u32::from(flat.end)).expect("end");
        let raw = yaml.get(lo..hi).expect("valid utf8 slice");
        checked_scalars += assert_scalar_flag_parity(flat.kind, raw, flags);
    }
    assert!(
        checked_scalars >= 50_usize,
        "expected exhaustive scalar coverage, got {checked_scalars}"
    );
}
