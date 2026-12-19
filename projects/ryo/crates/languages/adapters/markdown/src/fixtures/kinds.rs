//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.
use super::contract::{KindName, KindSample, Sample, SampleText, Why};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    EXTENSION_OFF, MARKUP, PROSE, SECTION, STRUCTURE, THROUGH_PARENT, TRIVIA, UNREAD_TEXT,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    syntax_types::kinds()
        .map(|kind| KindSample {
            kind: KindName(<&str>::from(syntax_types::kind_name(kind)).into()),
            bits: syntax_types::kind_bits(kind),
            sample: sample(kind),
        })
        .collect()
}

/// How the language shows a kind of its trees: the source whose tree holds it, for a kind a relation reads, and for every other the
/// reason no relation models it.
#[must_use = "returns the demonstration sample or unread reason for a grammar kind"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(Node::Root) => Sample::Node(SampleText("")),
        Kind::Node(Node::Html) => Sample::Node(SampleText("<!-- a -->\n")),
        Kind::Node(Node::InlineCode) => Sample::Token(SampleText("`a`\n")),
        Kind::Node(Node::Code) => Sample::Node(SampleText("```\na\n```\n")),
        Kind::Node(Node::Paragraph) => Sample::Node(SampleText("a\n")),
        Kind::Node(Node::Heading) => Sample::Node(SampleText("# a\n")),
        Kind::Node(Node::ListItem) => Sample::Node(SampleText("- a\n")),
        Kind::Node(Node::TableCell) => Sample::Node(SampleText("| a |\n|---|\n| b |\n")),
        Kind::Node(Node::Link) => Sample::Node(SampleText("[a](b)\n")),
        Kind::Node(Node::LinkReference) => Sample::Node(SampleText("[a][b]\n\n[b]: c\n")),
        Kind::Node(Node::Image) => Sample::Node(SampleText("![a](b)\n")),
        Kind::Node(Node::ImageReference) => Sample::Node(SampleText("![a][b]\n\n[b]: c\n")),
        Kind::Node(Node::FootnoteDefinition) => Sample::Node(SampleText("a[^1]\n\n[^1]: b\n")),
        Kind::Node(Node::Definition) => Sample::Token(SampleText("[a]\n\n[a]: b\n")),
        Kind::Node(
            Node::Blockquote
            | Node::List
            | Node::Table
            | Node::TableRow
            | Node::Emphasis
            | Node::Strong
            | Node::Delete
            | Node::FootnoteReference
            | Node::ThematicBreak,
        )
        | Kind::Extra(
            Extra::Yaml
            | Extra::Toml
            | Extra::InlineMath
            | Extra::Math
            | Extra::TaskChecked
            | Extra::TaskUnchecked,
        ) => Sample::Unread(Why(STRUCTURE)),
        Kind::Extra(
            Extra::DefinitionList
            | Extra::DefinitionListTitle
            | Extra::DefinitionListDefinition
            | Extra::Superscript
            | Extra::Subscript,
        ) => Sample::Unread(Why(EXTENSION_OFF)),
        Kind::Node(Node::Text | Node::Break) | Kind::Token(Token::LineEnding) => {
            Sample::Unread(Why(PROSE))
        }
        Kind::Token(Token::CodeFlowValue | Token::HtmlFlowData) => {
            Sample::Unread(Why(THROUGH_PARENT))
        }
        Kind::Extra(Extra::Markup) => Sample::Unread(Why(MARKUP)),
        Kind::Extra(Extra::Section) => Sample::Unread(Why(SECTION)),
        Kind::Token(Token::Whitespace) => Sample::Unread(Why(TRIVIA)),
        Kind::Extra(Extra::Error) => Sample::Unread(Why(UNREAD_TEXT)),
    }
}
