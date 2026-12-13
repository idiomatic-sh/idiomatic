//! The `inline_prose` service: classifies how inline Markdown elements contribute to a prose run,
//! with no IO and no ports.

use super::constants::{CODE_FENCE, WORD_SPACE};
use super::interface::InlineProse;
use super::types::{Code, Inline, Spoken, WordGap, Wording};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::{
    interface::FileView,
    types::{MarkdownSyntax, RowText},
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Instruments, PointName, Position, TreeRead as _};

/// Inline reader bound to the provider.
#[derive(Debug)]
pub(crate) struct InlineProseService<I, V> {
    /// The provider's instrumentation kit.
    instruments: I,
    /// Syntax operations selected by the provider.
    view: V,
}

impl<I: Instruments, V: FileView> InlineProseService<I, V> {
    /// Bind the view and kit for all requests.
    pub(crate) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
    /// Appends the words of the run at `at` to `out`, one space apart.
    fn gather(
        &self,
        syntax: &MarkdownSyntax<'_, impl Instruments>,
        at: Position,
        spoken: &mut Spoken,
        code: Code,
        out: &mut RowText,
    ) {
        for child in self.view.children(syntax, at) {
            let of = self.view.kind(syntax, child);
            let inline = if code == Code::Read && of == Kind::Node(Node::InlineCode) {
                Inline::Words
            } else {
                self.inline_of(of)
            };
            match inline {
                Inline::Words => {
                    let text = <&str>::from(self.view.written(syntax, child));
                    // The code a code span holds: its text inside its backtick strings, one space of padding on each side
                    // left out when both are there and the code is not all spaces (CommonMark 6.1).
                    let text = if of == Kind::Node(Node::InlineCode) {
                        let inner = text.trim_matches(CODE_FENCE);
                        inner
                            .strip_prefix(' ')
                            .and_then(|rest| rest.strip_suffix(' '))
                            .filter(|rest| !rest.trim().is_empty())
                            .unwrap_or(inner)
                    } else {
                        text
                    };
                    if text.starts_with(char::is_whitespace) {
                        spoken.gap = WordGap::Open;
                    }
                    for (place, word) in text.split_whitespace().enumerate() {
                        // Words are one space apart when something came between them: white space, a break, a mask.
                        if spoken.any == Wording::Words
                            && (place > 0 || spoken.gap == WordGap::Open)
                        {
                            out.0.push_str(<&str>::from(WORD_SPACE));
                        }
                        out.0.push_str(word);
                        spoken.any = Wording::Words;
                        spoken.gap = WordGap::Closed;
                    }
                    if text.ends_with(char::is_whitespace) {
                        spoken.gap = WordGap::Open;
                    }
                }
                Inline::Mask => spoken.gap = WordGap::Open,
                Inline::Holds => self.gather(syntax, child, spoken, code, out),
                Inline::Nothing => {}
            }
        }
    }
}
impl<I: Instruments, V: FileView> InlineProse for InlineProseService<I, V> {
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
    fn has_words(&self, syntax: &MarkdownSyntax<'_, impl Instruments>, at: Position) -> Wording {
        let spoken = self.view.children(syntax, at).any(|child| {
            match self.inline_of(self.view.kind(syntax, child)) {
                Inline::Words => !<&str>::from(self.view.written(syntax, child))
                    .trim()
                    .is_empty(),
                Inline::Holds => self.has_words(syntax, child) == Wording::Words,
                Inline::Mask | Inline::Nothing => false,
            }
        });
        if spoken {
            Wording::Words
        } else {
            Wording::Silent
        }
    }

    fn run_text(
        &self,
        syntax: &MarkdownSyntax<'_, impl Instruments>,
        at: Position,
        out: &mut RowText,
    ) {
        out.0.clear();
        let mut spoken = Spoken {
            any: Wording::Silent,
            gap: WordGap::Closed,
        };
        self.gather(syntax, at, &mut spoken, Code::Masked, out);
    }

    fn section_text(
        &self,
        syntax: &MarkdownSyntax<'_, impl Instruments>,
        at: Position,
        out: &mut RowText,
    ) {
        out.0.clear();
        let mut spoken = Spoken {
            any: Wording::Silent,
            gap: WordGap::Closed,
        };
        self.gather(syntax, at, &mut spoken, Code::Read, out);
    }

    fn visit_runs(
        &self,
        syntax: &MarkdownSyntax<'_, impl Instruments>,
        text: &mut RowText,
        mut visit: impl FnMut(Position, &RowText),
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(InlineProseService.visit_runs)
        )));
        for held in [
            Node::Paragraph,
            Node::Heading,
            Node::ListItem,
            Node::TableCell,
        ] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                if self.has_words(syntax, id) != Wording::Words {
                    continue;
                }
                self.run_text(syntax, id, text);
                visit(id, text);
            }
        }
        self.instruments.leave(start, &[]);
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
