//! The `walked_prose` service: reads the text of a run of a walked document, and the code a block or a span holds,
//! with no IO and no ports. A run is a paragraph, the title of a heading, a cell of a table, or the text an item of a list holds itself.
//! Its markup is joined away, its code, math and raw HTML are masked by a space, a break is a space, and the white space between
//! words is one space.

use super::interface::WalkedProse;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownSyntax, RowText};
use crate::domain::inline_prose::constants::{CODE_FENCE, WORD_SPACE};
use crate::domain::inline_prose::interface::InlineProse as _;
use crate::domain::inline_prose::service::InlineProseService;
use crate::domain::inline_prose::types::{Code, Inline, Spoken, WordGap, Wording};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Stateless service implementing `WalkedProse`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedProseService;

/// Appends the words of the run at `at` to `out`, one space apart.
fn gather(
    syntax: &MarkdownSyntax<'_>,
    at: Position,
    spoken: &mut Spoken,
    code: Code,
    out: &mut RowText,
) {
    for child in FileViewService.children(syntax, at) {
        let of = FileViewService.kind(syntax, child);
        let inline = if code == Code::Read && of == Kind::Node(Node::InlineCode) {
            Inline::Words
        } else {
            InlineProseService.inline_of(of)
        };
        match inline {
            Inline::Words => {
                let text = <&str>::from(FileViewService.written(syntax, child));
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
                    if spoken.any == Wording::Words && (place > 0 || spoken.gap == WordGap::Open) {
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
            Inline::Holds => gather(syntax, child, spoken, code, out),
            Inline::Nothing => {}
        }
    }
}

impl WalkedProse for WalkedProseService {
    fn has_words(&self, syntax: &MarkdownSyntax<'_>, at: Position) -> Wording {
        let spoken = FileViewService.children(syntax, at).any(|child| {
            match InlineProseService.inline_of(FileViewService.kind(syntax, child)) {
                Inline::Words => !<&str>::from(FileViewService.written(syntax, child))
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

    fn run_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText) {
        out.0.clear();
        let mut spoken = Spoken {
            any: Wording::Silent,
            gap: WordGap::Closed,
        };
        gather(syntax, at, &mut spoken, Code::Masked, out);
    }

    fn section_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText) {
        out.0.clear();
        let mut spoken = Spoken {
            any: Wording::Silent,
            gap: WordGap::Closed,
        };
        gather(syntax, at, &mut spoken, Code::Read, out);
    }

    fn code_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText) {
        out.0.clear();
        if FileViewService.kind(syntax, at) == Kind::Node(Node::InlineCode) {
            if let Some(text) = FileViewService.decoded(syntax, at) {
                out.0.push_str(<&str>::from(text));
            }
        } else {
            for child in FileViewService.children(syntax, at) {
                if FileViewService.kind(syntax, child) == Kind::Token(Token::CodeFlowValue)
                    && let Some(text) = FileViewService.decoded(syntax, child)
                {
                    out.0.push_str(<&str>::from(text));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
