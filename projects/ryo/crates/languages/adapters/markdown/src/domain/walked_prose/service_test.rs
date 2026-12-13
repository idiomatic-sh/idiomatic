//! The `walked_prose` service's cases: prose run normalization, heading titles, and decoded code.

use super::super::interface::WalkedProse as _;
use super::WalkedProseService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{Decodings, MarkdownSyntax, RowText, WalkBuffers};
use crate::domain::inline_prose::{interface::InlineProse as _, service::InlineProseService};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contracts::{parser, view};
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    ByteSlice, Count, FileId, FileTree, SourcePath, TreeRead as _, finished, writer,
};
use std::borrow::Cow;

/// Scenario exercising `WalkedProseService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Paragraph prose masks inline code with a space.
    ParagraphRun,
    /// Heading section title keeps inline code words.
    HeadingTitle,
    /// Fenced code block concatenates decoded code lines.
    FencedCode,
}

/// Scenario input.
type Input = Scenario;
/// Extracted text.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("paragraph_masks_inline_code_and_joins_emphasis"),
        word: Word::Succeeds,
        input: || Scenario::ParagraphRun,
        expect: Expect::Value(Cow::Borrowed("Hello world here")),
    },
    Case {
        name: CaseName("heading_title_reads_inline_code"),
        word: Word::Succeeds,
        input: || Scenario::HeadingTitle,
        expect: Expect::Value(Cow::Borrowed("Using ryo_markdown")),
    },
    Case {
        name: CaseName("fenced_code_reads_decoded_lines"),
        word: Word::Succeeds,
        input: || Scenario::FencedCode,
        expect: Expect::Value(Cow::Borrowed("let x = 1;\n")),
    },
];

/// Walks `source` into a `FileTree` and `Decodings` pair.
fn parse(source: &[u8]) -> (FileTree<crate::fixtures::contract::QuietKit>, Decodings) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    let mut walk = WalkBuffers::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        parser().read(
            SyntaxSource(source),
            &mut decodings,
            &mut walk,
            &mut builder,
        );
        let _: &FileTree<crate::fixtures::contract::QuietKit> = finished(&mut builder);
    }
    (tree, decodings)
}

/// Runs one `WalkedProseService` scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let kit = crate::fixtures::contract::QuietKit;
    let prose = WalkedProseService::new(
        kit,
        view(),
        crate::domain::walked_model::service::WalkedModelService::new(kit, view()),
        InlineProseService::new(kit, view()),
        crate::domain::labels::service::LabelsService::new(kit),
    );
    let inline = InlineProseService::new(kit, view());
    let mut out = RowText::default();
    match scenario {
        Scenario::ParagraphRun => {
            let source = b"Hello *world* `code` here\n";
            let (tree, decodings) = parse(source);
            let syntax = MarkdownSyntax {
                table: &tree,
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let para = *tree
                .ids_of_kind(kind_bits(Kind::Node(Node::Paragraph)))
                .first()
                .ok_or(())?;
            inline.run_text(&syntax, para, &mut out);
        }
        Scenario::HeadingTitle => {
            let source = b"# Using `ryo_markdown`\n";
            let (tree, decodings) = parse(source);
            let syntax = MarkdownSyntax {
                table: &tree,
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let heading = *tree
                .ids_of_kind(kind_bits(Kind::Node(Node::Heading)))
                .first()
                .ok_or(())?;
            inline.section_text(&syntax, heading, &mut out);
        }
        Scenario::FencedCode => {
            let source = b"```rust\nlet x = 1;\n```\n";
            let (tree, decodings) = parse(source);
            let syntax = MarkdownSyntax {
                table: &tree,
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let code = *tree
                .ids_of_kind(kind_bits(Kind::Node(Node::Code)))
                .first()
                .ok_or(())?;
            prose.code_text(&syntax, code, &mut out);
        }
    }
    Ok(Cow::Owned(out.0))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
