//! Contract rows every `SyntaxOutboundPort` implementation (real adapter and fake) must pass.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::model_view::types::PythonScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::SyntaxReadServicePort as _;
use ryo_language::{Count, FieldRequest, Position};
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
    adapter: &impl ParsedModuleServicePort<crate::fixtures::contract::QuietKit>,
    source: &str,
) -> Vec<(Kind, String)> {
    observations(
        adapter,
        crate::fixtures::contract::QuietKit,
        PythonSourceKind::Python,
        source,
    )
    .0
}

/// Collect the written tree and diagnostic count from a configured syntax reader.
pub(crate) fn observations<I, S>(
    adapter: &S,
    kit: I,
    source_kind: PythonSourceKind,
    source: &str,
) -> (Vec<(Kind, String)>, usize)
where
    I: ryo_language::Instruments,
    S: ParsedModuleServicePort<I>,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(kit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let file_writer = ryo_language::TreeRead::writer(&mut tree, kind_count);
    let mut scratch = PythonScratch::default();
    let mut reader = S::Reader::from((adapter, &mut *file_writer, &mut scratch));
    let path = match source_kind {
        PythonSourceKind::Python => "a.py",
        PythonSourceKind::Stub => "a.pyi",
    };
    reader
        .read(&request(path, source.as_bytes()))
        .expect("recoverable Python file");
    let finalized = S::parsed(&mut reader).expect("published module").table;
    let diagnostics = usize::from(ryo_language::FileSummary::from(finalized).errors);
    let mut collected = Vec::new();
    let total = usize::from(ryo_language::FileSummary::from(finalized).elements);
    for index in 0..total {
        let pos = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
        let kind = kind_of(ryo_language::Element::from((finalized, pos)).kind);
        let span = ryo_language::Element::from((finalized, pos)).span;
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
        let slice = source.get(start..end).unwrap_or_default().to_owned();
        collected.push((kind, slice));
    }
    (collected, diagnostics)
}

/// Standard file request for parser contract tests.
pub(crate) fn request<'a>(path: &'a str, source: &'a [u8]) -> ryo_language::WalkRequest<'a> {
    ryo_language::WalkRequest {
        path: ryo_language::SourcePath::from(path),
        source: ryo_language::ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        file: ryo_language::FileId::from(0_u32),
    }
}

/// Runs the shared `SyntaxOutboundPort` contract rows on `adapter`.
pub(crate) fn check(adapter: &impl ParsedModuleServicePort<crate::fixtures::contract::QuietKit>) {
    run(CASES, Word::Succeeds, |source| {
        let elements = elements_of(adapter, source);
        let ok = if source.is_empty() {
            !elements.is_empty()
        } else {
            elements.len() >= 2_usize
        };
        Ok(ok)
    });
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Verify exact spans and stub policy while reusing scratch across clean and malformed files.
fn check_reuse<S>(adapter: &S)
where
    S: ParsedModuleServicePort<crate::fixtures::contract::QuietKit>,
{
    use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
    use crate::fixtures::contract::QuietKit;
    use ryo_language::WalkError;
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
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
            "c.py",
            b"#c",
            BindingAnnotationTiming::Immediate,
            AnnotatedDeclarations::Unbound,
            None,
            clean,
        ),
    ] {
        let sink = ryo_language::TreeRead::writer(
            &mut tree,
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
        );
        let mut reader = S::Reader::from((adapter, &mut *sink, &mut scratch));
        assert!(matches!(S::parsed(&mut reader), Err(WalkError::Library)));
        let input = request(path, source);
        reader.read(&input).expect("recoverable input");
        assert_eq!(reader.read(&input), Err(WalkError::Library));
        let parsed = S::parsed(&mut reader).expect("completed file");
        assert_eq!(parsed.ast.annotations, annotations);
        assert_eq!(parsed.ast.declarations, declarations);
        assert_eq!(parsed.ast.recovered.as_deref(), recovered);
        assert_eq!(
            usize::from(ryo_language::FileSummary::from(parsed.table).elements),
            2
        );
        for (index, kind) in [
            (0_u32, Kind::Node(Node::Module)),
            (1_u32, Kind::Token(Token::Comment)),
        ] {
            let at = Position::from(index);
            assert_eq!(
                kind_of(ryo_language::Element::from((parsed.table, at)).kind),
                kind
            );
            assert_eq!(
                u32::from(ryo_language::Element::from((parsed.table, at)).parent),
                0
            );
            assert_eq!(
                u32::from(ryo_language::Element::from((parsed.table, at)).span.start),
                0
            );
            assert_eq!(
                usize::try_from(u32::from(
                    ryo_language::Element::from((parsed.table, at)).span.end
                )),
                Ok(source.len())
            );
        }
        assert_eq!(
            ryo_language::FileDiagnostics::from(parsed.table)
                .map(|error| (u32::from(error.start), u32::from(error.end)))
                .collect::<Vec<_>>(),
            errors
        );
        assert!(matches!(S::parsed(&mut reader), Err(WalkError::Library)));
    }
}
