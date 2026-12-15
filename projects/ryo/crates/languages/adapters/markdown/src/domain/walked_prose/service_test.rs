//! The `walked_prose` service's cases: prose run normalization, heading titles, and decoded code.
use super::interface::WalkedProseServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{
    MarkdownFile, MarkdownScratch, MarkdownSyntax, Modelled, RowText,
};
use crate::domain::inline_prose::interface::InlineProseServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModelServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use ryo_language::{
    ByteSlice, ByteSpan, Dictionaries, FileId, FrozenDictionary, Missing, NodeId, Offset, Position,
    ReportText, Rows, SourcePath, Symbol, TextId,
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

/// Runs one `WalkedProseService` scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let view = contracts::build_view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    let inline = crate::domain::inline_prose::factory::new(QuietKit, view.clone());
    let model = crate::domain::walked_model::factory::new(QuietKit, view.clone());
    let labels = crate::domain::labels::factory::new(QuietKit);
    let prose = super::factory::new(QuietKit, view, model, inline.clone(), labels);
    let mut out = RowText::default();
    match scenario {
        Scenario::ParagraphRun => {
            let source = b"Hello *world* `code` here\n";
            let (tree, decodings) = contracts::parse(QuietKit, source);
            let syntax = MarkdownSyntax {
                table: tree.as_ref(),
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let para = *tree.as_ref()[syntax_types::kind_bits(Kind::Node(Node::Paragraph))]
                .first()
                .ok_or(())?;
            inline.run_text(&syntax, para, &mut out);
        }
        Scenario::HeadingTitle => {
            let source = b"# Using `ryo_markdown`\n";
            let (tree, decodings) = contracts::parse(QuietKit, source);
            let syntax = MarkdownSyntax {
                table: tree.as_ref(),
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let heading = *tree.as_ref()[syntax_types::kind_bits(Kind::Node(Node::Heading))]
                .first()
                .ok_or(())?;
            inline.section_text(&syntax, heading, &mut out);
        }
        Scenario::FencedCode => {
            let source = b"```rust\nlet x = 1;\n```\n";
            let (tree, decodings) = contracts::parse(QuietKit, source);
            let syntax = MarkdownSyntax {
                table: tree.as_ref(),
                text: ByteSlice::from(&source[..]),
                file: FileId::from(0_u32),
                path: SourcePath::from("a.md"),
                decodings: &decodings,
            };
            let code = *tree.as_ref()[syntax_types::kind_bits(Kind::Node(Node::Code))]
                .first()
                .ok_or(())?;
            prose.code_text(&syntax, code, &mut out);
        }
    }
    Ok(Cow::Owned(out.0))
}

#[test]
fn succeeds() {
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::StringLiteral,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::walked_prose::service::WalkedProseService.string_literal_rows"
            ),
            "string_literal/input.md",
            include_bytes!("../../../tests/fixtures/relations/string_literal/input.md")
        ),
        3
    );
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Prose,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::walked_prose::service::WalkedProseService.prose_rows"
            ),
            "prose/input.md",
            include_bytes!("../../../tests/fixtures/relations/prose/input.md")
        ),
        11
    );
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Defines,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::walked_prose::service::WalkedProseService.defines_rows"
            ),
            "defines/input.md",
            include_bytes!("../../../tests/fixtures/relations/defines/input.md")
        ),
        8
    );
    let view = contracts::build_view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    let inline = crate::domain::inline_prose::factory::new(QuietKit, view.clone());
    let model = crate::domain::walked_model::factory::new(QuietKit, view.clone());
    let labels = crate::domain::labels::factory::new(QuietKit);
    check(&super::factory::new(QuietKit, view, model, inline, labels));
    cases::run(CASES, Word::Succeeds, subject);
}

/// Record every emitted row in order.
#[derive(Debug, PartialEq)]
struct Captured<R>(Vec<R>);

impl<R> Rows<R> for Captured<R> {
    fn write(&mut self, row: R) {
        self.0.push(row);
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial rows: {report:?} {missing:?}");
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial rows at {file:?}: {report:?} {missing:?}");
    }
}

/// The same title supplies a definition, masked prose and a decoded literal.
fn check(service: &impl WalkedProseServicePort<QuietKit>) {
    let source = b"# A `x`\nbody\n";
    let (tree, decodings) = contracts::parse(QuietKit, source);
    let file = FileId::from(0_u32);
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(source.as_slice()),
        file,
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let mut scratch = MarkdownScratch::default();
    let mut words = Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let id = NodeId::from(2_u64);
    let owner = NodeId::from(0_u64);
    let span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(8_u32),
    };
    let mut definitions = Captured(Vec::new());
    let expected_definitions = Captured(vec![ryo_language::DefinesRow {
        id,
        owner,
        span,
        file,
        kind: ryo_language::DeclarationKind::Section,
        refinement: Symbol::from(0_u32),
        name: Symbol::from(1_u32),
    }]);
    let model = crate::domain::walked_model::factory::new(
        QuietKit,
        contracts::build_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    );
    let mut walked = MarkdownFile {
        syntax,
        modelled: Modelled::Waiting,
        sections: &mut scratch.sections,
        text: &mut scratch.text,
        line_starts: &mut scratch.line_starts,
        target_joined: &mut scratch.target_joined,
        target_parts: &mut scratch.target_parts,
    };
    let document = model.sectioned(&mut walked);
    assert_ne!(definitions, expected_definitions);
    service.defines_rows(document, &mut words, &mut definitions);
    assert_eq!(definitions, expected_definitions);
    let mut runs = Captured(Vec::new());
    let expected_runs = Captured(vec![
        ryo_language::ProseRow {
            id: NodeId::from(3_u64),
            owner: id,
            span: ByteSpan {
                start: Offset::from(8_u32),
                end: Offset::from(13_u32),
            },
            file,
            text: Symbol::from(2_u32),
        },
        ryo_language::ProseRow {
            id,
            owner,
            span,
            file,
            text: Symbol::from(3_u32),
        },
    ]);
    let prose_document = model.sectioned(&mut walked);
    assert_ne!(runs, expected_runs);
    service.prose_rows(prose_document, &mut words, &mut runs);
    assert_eq!(runs, expected_runs);
    let mut literals = Captured(Vec::new());
    let expected_literals = Captured(vec![ryo_language::StringLiteralRow {
        occurrence: NodeId::from(6_u64),
        owner: id,
        span: ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(7_u32),
        },
        file,
        value: Symbol::from(4_u32),
        import: ryo_language::Flag::Lowered,
    }]);
    let mut out = RowText::default();
    let expected_code = RowText("x".to_owned());
    assert_ne!(out, expected_code);
    service.code_text(&syntax, Position::from(6_u32), &mut out);
    assert_eq!(out, expected_code);
    assert_ne!(literals, expected_literals);
    service.string_literal_rows(syntax, &mut out, &mut words, &mut literals);
    assert_eq!(literals, expected_literals);
    let dictionary = &words;
    assert_eq!(&dictionary[TextId::from(1_u32)], b"A x");
    assert_eq!(&dictionary[TextId::from(2_u32)], b"body");
    assert_eq!(&dictionary[TextId::from(3_u32)], b"A");
    assert_eq!(&dictionary[TextId::from(4_u32)], b"x");
}
