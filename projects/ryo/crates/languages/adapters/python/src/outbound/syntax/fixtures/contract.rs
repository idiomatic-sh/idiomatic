//! Contract rows every `SyntaxOutboundPort` implementation (real adapter and fake) must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_view::types::PythonScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::ParsedModuleServicePort as _;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Position;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use strum::EnumCount as _;

/// Python source text fed into the syntax port contract.
type Input = &'static str;
/// Whether the syntax port emitted a root module and expected elements.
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
        input: || "x = 1\n",
        expect: Expect::Value(true),
    },
];

/// Reads `source` through `adapter` and returns the sequence of `(Kind, slice)` elements written.
#[must_use = "caller asserts on the elements produced by the syntax adapter"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort<QuietKit>,
    source: &str,
) -> Vec<(Kind, String)> {
    observations(adapter, QuietKit, PythonSourceKind::Python, source).0
}

/// Collect the written tree and diagnostic count from a configured syntax reader.
pub(crate) fn observations<I, S>(
    adapter: &S,
    kit: I,
    source_kind: PythonSourceKind,
    source: &str,
) -> (Vec<(Kind, String)>, usize)
where
    I: Instruments,
    S: SyntaxOutboundPort<I>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(kit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let file_writer = TreeRead::writer(&mut tree, kind_count);
    let mut scratch = PythonScratch::default();
    let mut reader = S::Session::from((adapter, &mut *file_writer, &mut scratch));
    let path = match source_kind {
        PythonSourceKind::Python => "a.py",
        PythonSourceKind::Stub => "a.pyi",
    };
    reader
        .read(&request(path, source.as_bytes()))
        .expect("recoverable Python file");
    let finalized = reader.parsed().expect("published module").table;
    let diagnostics = usize::from(FileSummary::from(finalized).errors);
    let mut collected = Vec::new();
    let total = usize::from(FileSummary::from(finalized).elements);
    for index in 0..total {
        let pos = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
        let kind = syntax_types::kind_of(Element::from((finalized, pos)).kind);
        let span = Element::from((finalized, pos)).span;
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
        let slice = source.get(start..end).unwrap_or_default().to_owned();
        collected.push((kind, slice));
    }
    (collected, diagnostics)
}

/// Standard file request for parser contract tests.
pub(crate) fn request<'a>(path: &'a str, source: &'a [u8]) -> WalkRequest<'a> {
    WalkRequest {
        path: SourcePath::from(path),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
        file: FileId::from(0_u32),
    }
}

/// Runs the shared `SyntaxOutboundPort` contract rows on `adapter`.
pub(crate) fn check(adapter: &impl SyntaxOutboundPort<QuietKit>) {
    let configured = adapter.settings();
    cases::run(CASES, Word::Succeeds, |source| {
        let elements = elements_of(adapter, source);
        let ok = if source.is_empty() {
            !elements.is_empty()
        } else {
            elements.len() >= 2_usize
        };
        Ok(ok)
    });
    check_reuse(adapter);
    assert_eq!(
        adapter.settings(),
        configured,
        "file visits must retain the selected Python settings"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Verify exact spans and stub policy while reusing scratch across clean and malformed files.
fn check_reuse<S>(adapter: &S)
where
    S: SyntaxOutboundPort<QuietKit>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = PythonScratch::default();
    let clean: &[(u32, u32)] = &[];
    for (path, source, annotations, declarations, recovered, errors) in [
        (
            "a.py",
            b"#a".as_slice(),
            BindingAnnotationTiming::Immediate,
            AnnotatedDeclarations::Unbound,
            None,
            clean,
        ),
        (
            "b.pyi",
            b"#\xff",
            BindingAnnotationTiming::Deferred,
            AnnotatedDeclarations::Declared,
            Some("#$"),
            &[(1, 2)],
        ),
        (
            "mixed.py",
            b"#\xef\xbf\xbd\xe2\x82a\xffz",
            BindingAnnotationTiming::Immediate,
            AnnotatedDeclarations::Unbound,
            Some("#\u{fffd}$$a$z"),
            &[(4, 6), (7, 8)],
        ),
        (
            "adjacent.py",
            b"#\xff\xffok\xe2\x82",
            BindingAnnotationTiming::Immediate,
            AnnotatedDeclarations::Unbound,
            Some("#$$ok$$"),
            &[(1, 2), (2, 3), (5, 7)],
        ),
        (
            "c.py",
            b"#c",
            BindingAnnotationTiming::Immediate,
            AnnotatedDeclarations::Unbound,
            None,
            clean,
        ),
    ] {
        for demand in [TokenDemand::NodesOnly, TokenDemand::WithTokens] {
            let sink = tree.projected_writer(
                Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
                demand,
                Count::from(source.len()),
            );
            let mut reader = S::Session::from((adapter, &mut *sink, &mut scratch));
            assert!(matches!(reader.parsed(), Err(WalkError::Library)));
            let input = request(path, source);
            reader.read(&input).expect("recoverable input");
            assert_eq!(reader.read(&input), Err(WalkError::Library));
            let parsed = reader.parsed().expect("completed file");
            assert_eq!(parsed.ast.annotations, annotations);
            assert_eq!(parsed.ast.declarations, declarations);
            assert_eq!(
                parsed.ast.recovered.as_ref().map(|text| text.0.as_str()),
                recovered
            );
            let count = match demand {
                TokenDemand::NodesOnly => 1,
                TokenDemand::WithTokens => 2,
            };
            assert_eq!(usize::from(FileSummary::from(parsed.table).elements), count);
            for (index, kind) in [
                (0_u32, Kind::Node(Node::Module)),
                (1_u32, Kind::Token(Token::Comment)),
            ]
            .into_iter()
            .take(count)
            {
                let at = Position::from(index);
                assert_eq!(
                    syntax_types::kind_of(Element::from((parsed.table, at)).kind),
                    kind
                );
                assert_eq!(u32::from(Element::from((parsed.table, at)).parent), 0);
                assert_eq!(u32::from(Element::from((parsed.table, at)).span.start), 0);
                assert_eq!(
                    usize::try_from(u32::from(Element::from((parsed.table, at)).span.end)),
                    Ok(source.len())
                );
            }
            assert_eq!(
                ryo_language::DiagnosticRows::from(parsed.table)
                    .map(|error| (u32::from(error.start), u32::from(error.end)))
                    .collect::<Vec<_>>(),
                errors
            );
            assert!(matches!(reader.parsed(), Err(WalkError::Library)));
        }
    }
}
