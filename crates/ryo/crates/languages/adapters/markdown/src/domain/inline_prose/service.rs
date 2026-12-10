//! The `inline_prose` service: classifies how inline Markdown elements contribute to a prose run,
//! with no IO and no ports.

use super::interface::InlineProse;
use super::types::Inline;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Stateless service implementing `InlineProse`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InlineProseService;

impl InlineProse for InlineProseService {
    fn inline_of(&self, of: Kind) -> Inline {
        if of == Kind::Node(Node::Text) {
            Inline::Words
        } else if matches!(
            of,
            Kind::Token(Token::LineEnding | Token::HtmlFlowData)
                | Kind::Node(Node::Break | Node::InlineCode | Node::Html)
                | Kind::Extra(Extra::InlineMath)
        ) {
            Inline::Mask
        } else if matches!(
            of,
            Kind::Node(
                Node::Emphasis
                    | Node::Strong
                    | Node::Delete
                    | Node::Link
                    | Node::LinkReference
                    | Node::Image
                    | Node::ImageReference
            ) | Kind::Extra(Extra::Superscript | Extra::Subscript)
        ) {
            Inline::Holds
        } else {
            Inline::Nothing
        }
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
