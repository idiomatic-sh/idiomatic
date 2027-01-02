//! Contract, scaling, and bounded-storage telemetry proofs for `SyntaxTreePulldownTreeAdapter`.

use super::adapter::SyntaxTreePulldownTreeAdapter;
use super::constants::{SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::passes::{arena, parse, tokens};
use super::schemas;
use super::types::{
    MdNodeRecord, MdSource, MdStorage, NodeLink, NormalizedLabel, OpenFrame, PendingLinkDef,
    RefCount, SourceLen, VerbatimSpan,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, Offset, OutcomeName, PointName,
    SyntaxAcceptance,
};
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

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

impl TreeConsumerServicePort for NoopConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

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

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "tokens")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct MarkdownAdapterProvider<P>(P);

struct MarkdownProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a MarkdownAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for MarkdownProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a MarkdownAdapterProvider<P>,
            TreeSessionContext<'a, C, P::Storage>,
        ),
    ) -> Self {
        Self(P::Session::from((
            &provider.0,
            TreeSessionContext {
                consumer: context.consumer,
                storage: context.storage,
            },
        )))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for MarkdownProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for MarkdownAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("document"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MarkdownProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct MarkdownStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<MdStorage> for MarkdownStorageProbe {
    fn sample(&self, storage: &MdStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<MdNodeRecord>())
            .saturating_add(storage.text_buf.0.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<OpenFrame>()),
            )
            .saturating_add(
                storage
                    .verbatim_spans
                    .capacity()
                    .saturating_mul(size_of::<VerbatimSpan>()),
            )
            .saturating_add(
                storage
                    .link_ref_counts
                    .capacity()
                    .saturating_mul(size_of::<(NormalizedLabel, RefCount)>()),
            )
            .saturating_add(
                storage
                    .footnote_ref_counts
                    .capacity()
                    .saturating_mul(size_of::<(NormalizedLabel, RefCount)>()),
            )
            .saturating_add(
                storage
                    .link_defs
                    .capacity()
                    .saturating_mul(size_of::<PendingLinkDef>()),
            );
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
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
        let mut session = P::Session::from((
            adapter,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        session.open_tree(file, source)?
    };
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

#[derive(Clone, Copy)]
enum Scenario {
    OpenFile(&'static str, &'static [u8]),
    LinkDefScaling,
    BlankLineScaling,
    ProbedLazinessAndStorage,
}

type Input = Scenario;
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_markdown_document"),
        word: Word::Succeeds,
        input: || Scenario::OpenFile("doc.md", b"# Hello\n"),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("link_definition_insertion_scales_linearly"),
        word: Word::Succeeds,
        input: || Scenario::LinkDefScaling,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("blank_line_ownership_scales_linearly"),
        word: Word::Succeeds,
        input: || Scenario::BlankLineScaling,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("markdown_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Scenario::ProbedLazinessAndStorage,
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_invalid_utf8_markdown"),
        word: Word::Refuses,
        input: || Scenario::OpenFile("bad.md", &[0xff_u8, 0xfe_u8]),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn measure_link_definitions(count: usize) -> (usize, usize) {
    let mut src = String::with_capacity(count * 32_usize);
    for idx in 0_usize..count {
        writeln!(
            src,
            "Paragraph {idx} [r{idx}].\n\n[r{idx}]: https://example.com/{idx}\n"
        )
        .expect("format markdown");
    }
    let full_len = schemas::validate_source_len(src.len()).expect("valid len");
    let mut storage = arena::empty_storage();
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
    (storage.link_def_steps.0, def_count)
}

fn verify_link_definition_scaling() {
    let (steps_128, defs_128) = measure_link_definitions(128_usize);
    let (steps_512, defs_512) = measure_link_definitions(512_usize);
    assert_eq!(defs_128, 128_usize);
    assert_eq!(defs_512, 512_usize);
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
    let mut src = String::with_capacity(count * 24_usize + 128_usize);
    for idx in 0_usize..count {
        writeln!(src, "Paragraph {idx}.\n").expect("format paragraph");
    }
    src.push_str("> quoted line 1\n>\n> quoted line 2\n\n- item 1\n\n  item 1 cont\n");
    let full_len = schemas::validate_source_len(src.len()).expect("valid len");
    let mut storage = arena::empty_storage();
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
    (lazy.blank_line_steps.0, root_blanks, container_blanks)
}

fn verify_blank_line_scaling() {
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

fn verify_probed_laziness_and_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = SyntaxTreePulldownTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = MarkdownAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<MdNodeRecord>())
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<OpenFrame>()))
        .saturating_add(64_usize.saturating_mul(size_of::<VerbatimSpan>()))
        .saturating_add(128_usize.saturating_mul(size_of::<(NormalizedLabel, RefCount)>()))
        .saturating_add(64_usize.saturating_mul(size_of::<(NormalizedLabel, RefCount)>()))
        .saturating_add(64_usize.saturating_mul(size_of::<PendingLinkDef>()));
    let probe = MarkdownStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "doc.md",
            tiny: "# Hi\n",
            prefix: "",
            unit: "<!-- note -->\n## Section\n\nParagraph with `code` and [link](https://example.com).\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::OpenFile(file, source) => {
            let adapter = super::factory::new(QuietKit);
            open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
        }
        Scenario::LinkDefScaling => {
            verify_link_definition_scaling();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::BlankLineScaling => {
            verify_blank_line_scaling();
            Ok(SyntaxAcceptance::Accepted)
        }
        Scenario::ProbedLazinessAndStorage => {
            verify_probed_laziness_and_storage();
            Ok(SyntaxAcceptance::Accepted)
        }
    }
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
