//! The `prose` service's cases: classifying inline Markdown kinds.

use super::interface::InlineProseServicePort;
use super::types::Inline;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;

/// Syntax kind to classify.
type Input = Kind;
/// Inline contribution category.
type Value = Inline;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("text_node_contributes_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Text),
        expect: Expect::Value(Inline::Words),
    },
    Case {
        name: CaseName("inline_code_and_line_ending_mask_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::InlineCode),
        expect: Expect::Value(Inline::Mask),
    },
    Case {
        name: CaseName("emphasis_holds_nested_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Emphasis),
        expect: Expect::Value(Inline::Holds),
    },
    Case {
        name: CaseName("markup_and_whitespace_contribute_nothing"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::Whitespace),
        expect: Expect::Value(Inline::Nothing),
    },
    Case {
        name: CaseName("inline_math_masks_words"),
        word: Word::Succeeds,
        input: || Kind::Extra(Extra::InlineMath),
        expect: Expect::Value(Inline::Mask),
    },
];

/// Classifies one Markdown syntax kind.
fn subject(kind: Input) -> Value {
    super::factory::new(
        QuietKit,
        crate::fixtures::contracts::build_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    )
    .inline_of(kind)
}

#[test]
fn succeeds() {
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Prose,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::inline_prose::service::InlineProseService.visit_runs"
            ),
            "prose/input.md",
            include_bytes!("../../../tests/fixtures/relations/prose/input.md")
        ),
        11
    );
    check(&super::factory::new(
        QuietKit,
        crate::fixtures::contracts::build_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    ));
    run(CASES, Word::Succeeds, |kind| Ok(subject(kind)));
}

/// The title retains inline code while its prose run masks the same bytes.
fn check(service: &impl InlineProseServicePort<QuietKit>) {
    use super::types::Wording;
    use crate::domain::file_view::types::{MarkdownSyntax, RowText};
    use ryo_language::{ByteSlice, FileId, Position, SourcePath};
    let source = b"# Hello `world`\n";
    let (tree, decodings) = crate::fixtures::contracts::parse(QuietKit, source);
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(source.as_slice()),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let at = Position::from(2_u32);
    assert_eq!(
        service.inline_of(Kind::Node(Node::InlineCode)),
        Inline::Mask
    );
    assert_eq!(service.has_words(&syntax, at), Wording::Words);
    let mut out = RowText::default();
    let masked = RowText("Hello".to_owned());
    let title = RowText("Hello world".to_owned());
    assert_ne!(out, masked);
    service.run_text(&syntax, at, &mut out);
    assert_eq!(out, masked);
    assert_ne!(out, title);
    service.section_text(&syntax, at, &mut out);
    assert_eq!(out, title);
    let mut runs = Vec::new();
    assert_ne!(out, masked);
    service.visit_runs(&syntax, &mut out, |id, text| runs.push((id, text.clone())));
    assert_eq!(out, masked);
    assert_eq!(runs, [(at, masked)]);
}
