//! The `walked_prose` service: reads the text of a run of a walked document, and the code a block or a span holds,
//! and writes the requested rows in document order. A run is a paragraph, the title of a heading, a cell of a table, or the text an item of a list holds itself.
//! Its markup is joined away, its code, math and raw HTML are masked by a space, a break is a space, and the white space between
//! words is one space.

use super::interface::WalkedProse;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownSyntax, RowText, SectionedFile};
use crate::domain::inline_prose::interface::InlineProse as _;
use crate::domain::inline_prose::service::InlineProseService;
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

impl<I: ryo_language::Instruments> WalkedProse for WalkedProseService<'_, I> {
    fn defines_rows(
        &self,
        document: SectionedFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
                        InlineProseService::new(self.instruments).section_text(&syntax, id, text);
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
        document: SectionedFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
        InlineProseService::new(self.instruments).visit_runs(&syntax, text, |id, text| {
            rows.write(ProseRow {
                id: FileViewService.node_cell(&syntax, id),
                owner: WalkedModelService.owner(&syntax, sections, id),
                text: FileViewService.word(words, NameText::from(text.0.as_str())),
                file: syntax.file,
                span: FileViewService.span_at(&syntax, id),
            });
        });
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: MarkdownSyntax<'_, impl ryo_language::Instruments>,
        text: &mut RowText,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
    fn code_text(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
        out: &mut RowText,
    ) {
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
