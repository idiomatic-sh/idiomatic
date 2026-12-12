//! The `walked_prose` service: reads the text of a run of a walked document, and the code a block or a span holds,
//! and writes the requested rows in document order. A run is a paragraph, the title of a heading, a cell of a table, or the text an item of a list holds itself.
//! Its markup is joined away, its code, math and raw HTML are masked by a space, a break is a space, and the white space between
//! words is one space.

use super::interface::WalkedProse;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownSyntax, RowText, SectionedFile};
use crate::domain::inline_prose::constants::{CODE_FENCE, WORD_SPACE};
use crate::domain::inline_prose::interface::InlineProse as _;
use crate::domain::inline_prose::service::InlineProseService;
use crate::domain::inline_prose::types::{Code, Inline, Spoken, WordGap, Wording};
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::labels::types::{Defined, HtmlSpan, HtmlText};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_name};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use ryo_language::Position;
use ryo_language::{
    DeclarationKind, DefinesRow, Flag, NameText, ProseRow, StringLiteralRow, TreeRead as _,
};

/// Text writers borrowing the requesting worker's kit.
#[derive(Debug)]
pub(crate) struct WalkedProseService<'i, I> {
    /// Instruments chosen when linking the provider.
    instruments: &'i I,
}

impl<'i, I> WalkedProseService<'i, I> {
    /// Borrow the selected kit for one file request.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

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

impl<I: ryo_language::Instruments> WalkedProse for WalkedProseService<'_, I> {
    fn defines_rows(
        &self,
        document: SectionedFile<'_>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<DefinesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.defines_rows)
            )));
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = document;
        for held in [Node::Heading, Node::FootnoteDefinition, Node::Definition] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                let refinement = FileViewService.word(words, kind_name(Kind::Node(held)));
                match WalkedModelService.defined(&syntax, id) {
                    Defined::Section => {
                        self.section_text(&syntax, id, text);
                        rows.write(DefinesRow {
                            id: FileViewService.node_cell(&syntax, id),
                            kind: DeclarationKind::Section,
                            refinement,
                            name: FileViewService.word(words, NameText::from(text.0.as_str())),
                            owner: WalkedModelService.owner(&syntax, sections, id),
                            file: syntax.file,
                            span: FileViewService.span_at(&syntax, id),
                        });
                    }
                    Defined::Label(label) => rows.write(DefinesRow {
                        id: FileViewService.node_cell(&syntax, id),
                        kind: DeclarationKind::Label,
                        refinement,
                        name: FileViewService.word(words, NameText::from(label.0)),
                        owner: WalkedModelService.owner(&syntax, sections, id),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                    }),
                    Defined::Nothing => {}
                }
            }
        }
        let html = Kind::Node(Node::Html);
        let ids = syntax.table.ids_of_kind(kind_bits(html));
        if !ids.is_empty() {
            let refinement = FileViewService.word(words, kind_name(html));
            let spans = ids.iter().map(|&id| HtmlSpan {
                id,
                html: HtmlText(<&str>::from(FileViewService.written(&syntax, id))),
            });
            LabelsService::new(self.instruments).visit_anchors(spans, |id, anchor| {
                rows.write(DefinesRow {
                    id: FileViewService.node_cell(&syntax, id),
                    kind: DeclarationKind::Label,
                    refinement,
                    name: FileViewService.word(words, NameText::from(anchor.0)),
                    owner: WalkedModelService.owner(&syntax, sections, id),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                });
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn prose_rows(
        &self,
        document: SectionedFile<'_>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ProseRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.prose_rows)
            )));
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = document;
        for held in [
            Node::Paragraph,
            Node::Heading,
            Node::ListItem,
            Node::TableCell,
        ] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                if self.has_words(&syntax, id) != Wording::Words {
                    continue;
                }
                self.run_text(&syntax, id, text);
                rows.write(ProseRow {
                    id: FileViewService.node_cell(&syntax, id),
                    owner: WalkedModelService.owner(&syntax, sections, id),
                    text: FileViewService.word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: MarkdownSyntax<'_>,
        text: &mut RowText,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.string_literal_rows)
            )));
        for held in [Node::InlineCode, Node::Code] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                self.code_text(&syntax, id, text);
                rows.write(StringLiteralRow {
                    occurrence: FileViewService.node_cell(&syntax, id),
                    owner: FileViewService.node_cell(&syntax, FileViewService.parent(&syntax, id)),
                    value: FileViewService.word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                    import: Flag::Lowered,
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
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
