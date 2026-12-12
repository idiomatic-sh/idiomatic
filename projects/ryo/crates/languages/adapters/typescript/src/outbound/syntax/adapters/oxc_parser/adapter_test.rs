//! The `oxc_parser` adapter of the syntax port: runs the port contract and pinned standard checks.

use super::adapter::SyntaxOxcParserAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{FlowFacts, SemanticFacts};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::{Dialect, PatternNode};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::fixtures::contract::{check, elements_of};
use crate::outbound::syntax::interface::SyntaxPort as _;
use crate::outbound::syntax::types::{SyntaxSource, WalkBuffers};
use ryo_language::{Count, FileTree, TreeText as _, finished, writer};
use std::path::Path;
use strum::EnumCount as _;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// Empty file produces only the `program` root node.
    EmptyRoot,
    /// Pinned `typescript-estree` reference dump under `tests/fixtures/standard/output.txt` matches root projection.
    PinnedStandard,
    /// Negative control: comparing a mismatched root reports a difference.
    WrongTreeIsADifference,
    /// Pure syntax walk skips `oxc_semantic`, while lazy `read_semantics` reports early errors.
    SemanticEarlyErrorDeferredToLazyPass,
    /// Standalone `read_semantics` and piggybacked `read_flow(..., Some)` produce identical facts.
    PiggybackedSemanticsMatchesStandalone,
}

/// Adapter test input.
type Input = Ask;
/// Empty string on pass, or diagnostic message on mismatch.
type Value = String;
/// Failure type (infallible for these cases).
type Failure = ();

/// Adapter-specific syntax cases, including pinned standard verification and negative control.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_empty_file_is_its_program_root"),
        word: Word::Succeeds,
        input: || Ask::EmptyRoot,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("pinned_standard_trees_match_typescript_estree"),
        word: Word::Succeeds,
        input: || Ask::PinnedStandard,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("wrong_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Ask::WrongTreeIsADifference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("semantic_early_error_deferred_to_lazy_pass"),
        word: Word::Succeeds,
        input: || Ask::SemanticEarlyErrorDeferredToLazyPass,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("piggybacked_semantics_matches_standalone"),
        word: Word::Succeeds,
        input: || Ask::PiggybackedSemanticsMatchesStandalone,
        expect: Expect::Value(String::new()),
    },
];

/// Compares `actual_root` kind name against the root node line of a pinned `typescript-estree` dump.
fn diff_root(actual_root: &str, dump: &str) -> Option<String> {
    let expected_root = dump
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next() == Some("tree")
                && parts.next() == Some("0")
                && parts.next() == Some("N")
            {
                parts.next()
            } else {
                None
            }
        })
        .unwrap_or_default();
    if actual_root == expected_root {
        None
    } else {
        Some(format!("expected {expected_root}, got {actual_root}"))
    }
}

/// Evaluates one `Ask` case against `SyntaxOxcParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = SyntaxOxcParserAdapter;
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standard");
    match ask {
        Ask::EmptyRoot => {
            check(&adapter);
            let elements = elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)));
            if first != Some("program") || elements.len() != 1_usize {
                return format!("unexpected empty elements: {elements:?}");
            }
            String::new()
        }
        Ask::PinnedStandard => {
            let dump_path = standard.join("output.txt");
            let dump = match std::fs::read_to_string(&dump_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", dump_path.display()),
            };
            let source_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/relations/function/input.tsx");
            let source = match std::fs::read_to_string(&source_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", source_path.display()),
            };
            let elements = elements_of(&adapter, &source);
            let root = elements
                .first()
                .map_or("", |(kind, _)| <&str>::from(kind_name(*kind)));
            diff_root(root, &dump).unwrap_or_default()
        }
        Ask::WrongTreeIsADifference => {
            if diff_root("identifier", "tree 0 N program 0 10\n").is_some() {
                String::new()
            } else {
                "negative control failed to report difference".to_owned()
            }
        }
        Ask::SemanticEarlyErrorDeferredToLazyPass => {
            let mut tree = FileTree::default();
            let kind_count =
                Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
            let mut file_writer = writer(&mut tree, kind_count);
            let mut buffers = WalkBuffers::default();
            let mut scratch =
                <SyntaxOxcParserAdapter as crate::outbound::syntax::interface::SyntaxPort>::Scratch::default();
            let source = "let dup = 1;\nlet dup = 2;\n";
            let walked = adapter.read(
                SyntaxSource(source.as_bytes()),
                Dialect::TypeScript,
                &mut file_writer,
                &mut buffers,
                &mut scratch,
            );
            if let Err(err) = walked {
                return format!("walk failed unexpectedly: {err:?}");
            }
            let finalized = finished(&mut file_writer);
            let parse_errors = usize::from(finalized.syntax_error_count());
            if parse_errors != 0_usize {
                return format!("syntax-only read unexpectedly ran oxc_semantic ({parse_errors})");
            }
            let mut semantics = SemanticFacts::default();
            adapter.read_semantics(
                SyntaxSource(source.as_bytes()),
                Dialect::TypeScript,
                finalized,
                &mut scratch,
                &mut semantics,
            );
            if semantics.diagnostics.is_empty() {
                "lazy read_semantics missed oxc_semantic duplicate-let early error".to_owned()
            } else {
                String::new()
            }
        }
        Ask::PiggybackedSemanticsMatchesStandalone => check_piggybacked_semantics(&adapter),
    }
}

/// Verifies standalone `read_semantics` and piggybacked `read_flow(..., Some)` produce equal facts.
fn check_piggybacked_semantics(adapter: &SyntaxOxcParserAdapter) -> String {
    let mut tree = FileTree::default();
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut file_writer = writer(&mut tree, kind_count);
    let mut buffers = WalkBuffers::default();
    let mut scratch =
        <SyntaxOxcParserAdapter as crate::outbound::syntax::interface::SyntaxPort>::Scratch::default();
    let source =
        "let dup = 1;\nlet dup = 2;\nfunction f(x: number) { const y = { x }; return y.x; }\n";
    if let Err(err) = adapter.read(
        SyntaxSource(source.as_bytes()),
        Dialect::TypeScript,
        &mut file_writer,
        &mut buffers,
        &mut scratch,
    ) {
        return format!("walk failed unexpectedly: {err:?}");
    }
    let finalized = finished(&mut file_writer);
    let mut standalone = SemanticFacts::default();
    adapter.read_semantics(
        SyntaxSource(source.as_bytes()),
        Dialect::TypeScript,
        finalized,
        &mut scratch,
        &mut standalone,
    );
    let mut flow = FlowFacts::default();
    let mut piggybacked = SemanticFacts::default();
    adapter.read_flow(
        SyntaxSource(source.as_bytes()),
        Dialect::TypeScript,
        finalized,
        &mut scratch,
        &mut flow,
        Some(&mut piggybacked),
    );
    if standalone == piggybacked && !flow.blocks.is_empty() {
        String::new()
    } else {
        format!("standalone semantics ({standalone:?}) diverged from piggybacked ({piggybacked:?})")
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
