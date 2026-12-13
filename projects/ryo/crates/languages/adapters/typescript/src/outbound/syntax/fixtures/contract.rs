//! Shared contract rows every `SyntaxOutboundPort` implementation (real adapter and fake) must pass.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::{FlowInput, FlowScope, SyntaxSource, WalkBuffers};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Dialect, Kind, PatternNode};
use crate::domain::tokens::types::Token;
use ryo_language::{
    Count, NameText, Position, SourceWords, TreeRead as _, WordForm, finished, writer,
};
use strum::EnumCount as _;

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
    S: SyntaxOutboundPort<crate::fixtures::contract::QuietKit>,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut file_writer = writer(&mut tree, kind_count);
    let mut buffers = WalkBuffers::default();
    let mut scratch = S::Scratch::default();
    let walked = adapter.read(
        SyntaxSource(source.as_bytes()),
        Dialect::TypeScript,
        &mut file_writer,
        &mut buffers,
        &mut scratch,
    );
    assert!(
        walked.is_ok(),
        "syntax adapter must read valid source: {walked:?}"
    );
    let finalized = finished(&mut file_writer);
    let total = usize::from(finalized.element_count());
    let mut collected = Vec::with_capacity(total);
    for index in 0..total {
        let pos = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
        let kind = kind_of(finalized.kind_of(pos));
        let span = finalized.span_of(pos);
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
    S: SyntaxOutboundPort<crate::fixtures::contract::QuietKit>,
{
    let words = adapter.source_words();
    let SourceWords::Declared { identifier, .. } = words else {
        panic!("syntax adapter must declare source_words identifier test");
    };
    let mut forms = [WordForm::NotIdentifier; 2];
    identifier.classify(&[NameText::from("foo"), NameText::from("123")], &mut forms);
    assert_eq!(forms[0], WordForm::Identifier);
    run(CASES, Word::Succeeds, |source| {
        let elements = elements_of(adapter, source);
        let ok = if source.is_empty() {
            !elements.is_empty()
        } else {
            elements.len() >= 2_usize
        };
        Ok(ok)
    });
    let sample = "function f(x: number) { if (x > 0) return /a+/g.test('a'); return x; }\n";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut file_writer = writer(&mut tree, kind_count);
    let mut buffers = WalkBuffers::default();
    let mut scratch = S::Scratch::default();
    let walked = adapter.read(
        SyntaxSource(sample.as_bytes()),
        Dialect::TypeScript,
        &mut file_writer,
        &mut buffers,
        &mut scratch,
    );
    assert!(walked.is_ok(), "contract read failed: {walked:?}");
    let finalized = finished(&mut file_writer);
    adapter.read_semantics(
        SyntaxSource(sample.as_bytes()),
        Dialect::TypeScript,
        finalized,
        &mut scratch,
        &mut buffers.semantics,
    );
    adapter.read_flow(
        FlowInput {
            text: SyntaxSource(sample.as_bytes()),
            dialect: Dialect::TypeScript,
            scope: FlowScope::GraphOnly,
        },
        finalized,
        &mut scratch,
        &mut buffers.flow,
        None,
    );
    adapter.read_flow(
        FlowInput {
            text: SyntaxSource(sample.as_bytes()),
            dialect: Dialect::TypeScript,
            scope: FlowScope::NodesOnly,
        },
        finalized,
        &mut scratch,
        &mut buffers.flow,
        None,
    );
    adapter.read_patterns(
        SyntaxSource(sample.as_bytes()),
        finalized,
        &buffers.decoded,
        Some(&buffers.semantics),
        &mut buffers.patterns,
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
