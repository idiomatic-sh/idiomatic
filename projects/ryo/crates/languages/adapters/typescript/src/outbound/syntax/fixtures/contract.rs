//! Shared contract rows every `SyntaxOutboundPort` implementation (real adapter and fake) must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::FlowSemanticsOutput;
use crate::domain::file_view::types::PatternSemantics;
use crate::domain::file_view::types::{FlowInput, FlowScope, ParserScratch, ScriptInput};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Dialect, Kind, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use strum::EnumCount as _;

/// Requests use the same native path rules as the walk.
pub(crate) fn request<'a>(source: &'a [u8], path: &'a str) -> WalkRequest<'a> {
    WalkRequest {
        path: SourcePath::from(path),
        source: ByteSlice::from(source),
        file: FileId::from(0_u32),
        fields: FieldRequest::Wanted,
    }
}

/// Bind the writer and scratch before submitting a file.
pub(crate) fn read<I, S>(
    adapter: &S,
    writer: &mut impl TreeRead,
    scratch: &mut S::Scratch,
    request: &WalkRequest<'_>,
) -> Result<(), WalkError>
where
    I: Instruments,
    S: SyntaxReadServicePort<I>,
{
    S::Reader::from((adapter, writer, scratch)).read(request)
}

/// TypeScript source text fed into the syntax port contract.
type Input = &'static str;
/// Whether the syntax port emitted a root program and expected elements.
type Value = bool;
/// Failure type (infallible for contract rows).
type Failure = ();

/// Shared contract rows run against every `SyntaxOutboundPort` implementation.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_empty_file_writes_at_least_its_root"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_non_empty_file_writes_root_and_children"),
        word: Word::Succeeds,
        input: || "const x: number = 1;\n",
        expect: Expect::Value(true),
    },
];

/// Reads `source` through `adapter` and returns the sequence of `(Kind, slice)` elements written.
#[must_use = "caller asserts on the elements produced by the syntax adapter"]
pub(crate) fn elements_of<S>(adapter: &S, source: &str) -> Vec<(Kind, String)>
where
    S: SyntaxOutboundPort + SyntaxReadServicePort<QuietKit, Scratch = ParserScratch<S::Projection>>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let file_writer = TreeRead::writer(&mut tree, kind_count);
    let mut scratch = ParserScratch::default();
    let walked = read(
        adapter,
        &mut *file_writer,
        &mut scratch,
        &request(source.as_bytes(), "sample.ts"),
    );
    assert!(
        walked.is_ok(),
        "syntax adapter must read valid source: {walked:?}"
    );
    let finalized = TreeRead::finished(file_writer).as_ref();
    let total = usize::from(FileSummary::from(finalized).elements);
    let mut collected = Vec::with_capacity(total);
    for index in 0..total {
        let pos = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
        let kind = syntax_types::kind_of(Element::from((finalized, pos)).kind);
        let span = Element::from((finalized, pos)).span;
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
        let slice = source.get(start..end).unwrap_or_default().to_owned();
        collected.push((kind, slice));
    }
    collected
}

/// Runs the shared `SyntaxOutboundPort` contract rows on `adapter`.
pub(crate) fn check<S>(adapter: &S)
where
    S: SyntaxOutboundPort + SyntaxReadServicePort<QuietKit, Scratch = ParserScratch<S::Projection>>,
{
    assert_eq!(
        <&str>::from(adapter.readable(ByteSlice::from(&b"ok\xff"[..]))),
        "ok"
    );
    let words = adapter.source_words();
    let SourceWords::Declared { .. } = words else {
        panic!("syntax adapter must declare source_words identifier test");
    };
    let mut forms = [WordForm::NotIdentifier; 2];
    adapter.classify_source_words(&[NameText::from("foo"), NameText::from("123")], &mut forms);
    assert_eq!(forms[0], WordForm::Identifier);
    cases::run(CASES, Word::Succeeds, |source| {
        let elements = elements_of(adapter, source);
        let ok = if source.is_empty() {
            !elements.is_empty()
        } else {
            elements.len() >= 2_usize
        };
        Ok(ok)
    });
    let sample = "function f(x: number) { if (x > 0) return /a+/g.test('a'); return x; }\n";
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let file_writer = TreeRead::writer(&mut tree, kind_count);
    let mut scratch = ParserScratch::default();
    let walked = read(
        adapter,
        &mut *file_writer,
        &mut scratch,
        &request(sample.as_bytes(), "sample.ts"),
    );
    assert!(walked.is_ok(), "contract read failed: {walked:?}");
    let finalized = TreeRead::finished(file_writer).as_ref();
    let ParserScratch {
        walk: buffers,
        projection: scratch,
    } = &mut scratch;
    let script = ScriptInput {
        text: ByteSlice::from(sample.as_bytes()),
        dialect: Dialect::TypeScript,
    };
    assert_eq!(<&str>::from(adapter.readable(script.text)), sample);
    adapter.read_semantics(script, finalized, scratch, &mut buffers.semantics);
    adapter.read_flow(
        FlowInput {
            script,
            scope: FlowScope::GraphOnly,
        },
        finalized,
        scratch,
        &mut buffers.flow,
        FlowSemanticsOutput::Skip,
    );
    adapter.read_flow(
        FlowInput {
            script,
            scope: FlowScope::NodesOnly,
        },
        finalized,
        scratch,
        &mut buffers.flow,
        FlowSemanticsOutput::Skip,
    );
    adapter.read_patterns(
        script.text,
        finalized,
        &buffers.decoded,
        PatternSemantics::Present(&buffers.semantics),
        &mut buffers.patterns,
    );
    adapter.release()(scratch);
    check_dialect_binding(adapter);
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// A recovery token and its diagnostic must not survive into a subsequent file.
fn check_reuse<S>(adapter: &S)
where
    S: SyntaxReadServicePort<QuietKit>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    for (source, child, acceptance, errors) in [
        (
            b"// first".as_slice(),
            Kind::Token(Token::Line),
            SyntaxAcceptance::Accepted,
            0_usize,
        ),
        (
            b"\xff",
            Kind::Extra(Extra::Error),
            SyntaxAcceptance::Rejected,
            1,
        ),
        (
            b"/*ok*/",
            Kind::Token(Token::Block),
            SyntaxAcceptance::Accepted,
            0,
        ),
    ] {
        let output = TreeRead::writer(&mut tree, kinds);
        read(
            adapter,
            &mut *output,
            &mut scratch,
            &request(source, "sample.ts"),
        )
        .expect("recover invalid source");
        let table = TreeRead::finished(output).as_ref();
        assert_eq!(FileSummary::from(table).acceptance, acceptance);
        assert_eq!(usize::from(FileSummary::from(table).errors), errors);
        assert_eq!(usize::from(FileSummary::from(table).elements), 2);
        for (index, kind) in [(0_u32, Kind::Node(Node::Program)), (1_u32, child)] {
            let at = Position::from(index);
            assert_eq!(syntax_types::kind_of(Element::from((table, at)).kind), kind);
            assert_eq!(Element::from((table, at)).parent, Position::from(0_u32));
            let span = Element::from((table, at)).span;
            assert_eq!(u32::from(span.start), 0);
            assert_eq!(usize::try_from(u32::from(span.end)), Ok(source.len()));
        }
    }
}

/// The grammar belongs to one reader. Reusing its buffers must not retain that selection.
fn check_dialect_binding<S>(adapter: &S)
where
    S: SyntaxOutboundPort + SyntaxReadServicePort<QuietKit, Scratch = ParserScratch<S::Projection>>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = ParserScratch::default();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = b"const node: JSX.Element = <p/>;";
    for host in ["page.vue", "page.svelte"] {
        let embedded = request(source, host);
        let output = TreeRead::writer(&mut tree, kinds);
        S::Script::from((adapter, &mut *output, &mut scratch, Dialect::Tsx))
            .read(&embedded)
            .expect("the host selected TSX");
        assert_eq!(
            TreeRead::finished(output).acceptance_of(),
            SyntaxAcceptance::Accepted
        );
        let unbound = TreeRead::writer(&mut tree, kinds);
        assert_eq!(
            read(adapter, &mut *unbound, &mut scratch, &embedded),
            Err(WalkError::Unsupported)
        );
        let native = TreeRead::writer(&mut tree, kinds);
        read(
            adapter,
            &mut *native,
            &mut scratch,
            &request(source, "page.tsx"),
        )
        .expect("the native path selects TSX");
        assert_eq!(
            TreeRead::finished(native).acceptance_of(),
            SyntaxAcceptance::Accepted
        );
    }
}
