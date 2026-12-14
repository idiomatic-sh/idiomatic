//! Contract rows every `SyntaxOutboundPort` implementation (real adapter and fake) must pass.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::{PythonSourceKind, SyntaxSource, WalkOptions};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::node::types::{WalkBuffers, Walked};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Count, FieldRequest, Position, TreeRead as _, finished, writer};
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
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>,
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
pub(crate) fn observations<I>(
    adapter: &impl SyntaxOutboundPort<I>,
    kit: I,
    source_kind: PythonSourceKind,
    source: &str,
) -> (Vec<(Kind, String)>, usize)
where
    I: ryo_language::Instruments,
{
    use ryo_language::TreeText as _;
    let mut diagnostics = 0;
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(kit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let mut file_writer = writer(&mut tree, kind_count);
    let buffers = WalkBuffers::default();
    let mut collected = Vec::new();
    let mut consume = |walked: Walked<'_, '_, '_, I>, hosts: &mut Vec<Position>| match walked {
        Walked::Strings(_) => hosts.clear(),
        Walked::Whole(written, _walked_tree) => {
            let finalized = finished(written);
            diagnostics = usize::from(finalized.syntax_error_count());
            let total = usize::from(finalized.element_count());
            for index in 0..total {
                let pos = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
                let kind = kind_of(finalized.kind_of(pos));
                let span = finalized.span_of(pos);
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
                let slice = source.get(start..end).unwrap_or_default().to_owned();
                collected.push((kind, slice));
            }
            hosts.clear();
        }
    };
    let _returned = adapter.read(
        SyntaxSource(source.as_bytes()),
        WalkOptions {
            source_kind,
            emit_fields: FieldRequest::Wanted,
        },
        &mut file_writer,
        buffers,
        &mut consume,
    );
    (collected, diagnostics)
}

/// Runs the shared `SyntaxOutboundPort` contract rows on `adapter`.
pub(crate) fn check(adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>) {
    run(CASES, Word::Succeeds, |source| {
        let elements = elements_of(adapter, source);
        let ok = if source.is_empty() {
            !elements.is_empty()
        } else {
            elements.len() >= 2_usize
        };
        Ok(ok)
    });
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
