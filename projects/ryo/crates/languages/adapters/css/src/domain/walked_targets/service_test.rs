//! Unit tests for `WalkedTargetsService`.

use super::interface::{WalkedTargets as _, WriteTargets as _};
use super::service::WalkedTargetsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{CssScratch, Syntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::factory::cssparser;
use crate::outbound::syntax::interface::SyntaxPort as _;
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
    let adapter = cssparser(crate::fixtures::contract::QuietKit);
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
                .any(|&at| WalkedTargetsService.import_token(&syntax, at).is_some());
            let mut has_specifier = false;
            WalkedTargetsService
                .writer(&crate::fixtures::contract::QuietKit)
                .string_owners(&syntax, |at, rule, _| {
                    has_specifier |=
                        WalkedTargetsService.specifier(&syntax, at, rule) == Flag::Raised;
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
            WalkedTargetsService
                .writer(&crate::fixtures::contract::QuietKit)
                .urls(&syntax, |at, target| {
                    if WalkedTargetsService.reference(&syntax, at).is_some() {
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
