//! Unit tests for `WalkedTargetsService`.

use super::interface::WalkedTargets as _;
use super::service::WalkedTargetsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{CssScratch, Syntax};
use crate::domain::nodes::{interface::Nodes as _, service::NodesService, types::Node};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::{interface::Tokens as _, service::TokensService};
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{ByteSlice, Count, FileId, Flag, SourcePath, TreeRead as _, finished, writer};

/// Scenarios exercising `WalkedTargetsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// `@import "a.css";` yields one import token and marks its string as an import specifier.
    ImportSpecifier,
    /// `url()` inside `@namespace` is excluded from references, while a declaration `url()` is kept.
    NamespaceVsReference,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = bool;
/// Infallible unit test.
type Failure = ();

/// Unit test cases for `walked_targets`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("import_marks_first_string_as_specifier"),
        word: Word::Succeeds,
        input: || Scenario::ImportSpecifier,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("namespace_url_is_excluded_and_property_url_is_reference"),
        word: Word::Succeeds,
        input: || Scenario::NamespaceVsReference,
        expect: Expect::Value(true),
    },
];

/// Runs one `walked_targets` scenario through the cssparser adapter.
fn subject(scenario: Input) -> Value {
    let kit = crate::fixtures::contract::QuietKit;
    let view =
        crate::domain::file_view::service::FileViewService::new(ryo_language::CellsService, kit);
    let nodes = NodesService::new(view.clone(), kit);
    let tokens = TokensService::new(view.clone(), kit);
    let targets = WalkedTargetsService::new(
        view,
        nodes.clone(),
        tokens.clone(),
        ryo_language::TargetsService,
        ryo_language::TermsService,
        kit,
    );
    let adapter = crate::fixtures::contracts::walk().ports.syntax;
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut scratch = CssScratch::default();
    match scenario {
        Scenario::ImportSpecifier => {
            let source = b"@import \"a.css\";";
            let mut sink = writer(&mut tree, Count::from(64_usize));
            adapter.read(
                SyntaxSource(source),
                SourcePath::from("site.css"),
                &mut scratch,
                &mut sink,
            );
            let built = finished(&mut sink);
            let syntax = Syntax {
                table: built,
                text: ByteSlice::from(source.as_slice()),
                file: FileId::from(0_u32),
                decodings: &scratch.decodings,
            };
            let has_import = built
                .ids_of_kind(kind_bits(Kind::Node(Node::AtRule)))
                .iter()
                .any(|&at| targets.import_token(&syntax, at).is_some());
            let mut has_specifier = false;
            nodes.emit_owned_string_rows(&syntax, |at, rule, _| {
                has_specifier |= targets.specifier(&syntax, at, rule) == Flag::Raised;
            });
            has_import && has_specifier
        }
        Scenario::NamespaceVsReference => {
            let source = b"@namespace url(http://example.com);\na { background: url(bg.png), url(\"overlay.png\"); }";
            let mut sink = writer(&mut tree, Count::from(64_usize));
            adapter.read(
                SyntaxSource(source),
                SourcePath::from("site.css"),
                &mut scratch,
                &mut sink,
            );
            let built = finished(&mut sink);
            let syntax = Syntax {
                table: built,
                text: ByteSlice::from(source.as_slice()),
                file: FileId::from(0_u32),
                decodings: &scratch.decodings,
            };
            let mut refs = Vec::new();
            tokens.emit_url_rows(&syntax, |at, target| {
                if targets.reference(&syntax, at).is_some() {
                    refs.push(<&str>::from(target));
                }
            });
            refs == ["bg.png", "overlay.png"]
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
