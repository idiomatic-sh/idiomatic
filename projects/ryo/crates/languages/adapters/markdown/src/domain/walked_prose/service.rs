//! The `walked_prose` service: reads the text of a run of a walked document, and the code a block or a span holds,
//! and writes the requested rows in document order. A run is a paragraph, the title of a heading, a cell of a table, or the text an item of a list holds itself.
//! Its markup is joined away, its code, math and raw HTML are masked by a space, a break is a space, and the white space between
//! words is one space.

use super::interface::WalkedProseServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{MarkdownSyntax, RowText, SectionedFile};
use crate::domain::inline_prose::interface::InlineProseServicePort;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Defined, HtmlSpan, HtmlText};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_name};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::Position;
use ryo_language::{
    DeclarationKind, DefinesRow, Flag, NameText, ProseRow, StringLiteralRow, TreeRead as _,
};

/// Prose operations for the current worker.
#[derive(Clone, Debug)]
pub(super) struct WalkedProseService<I, V, M, A, L> {
    /// Worker instrumentation.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
    /// Worker-bound model operations.
    model: M,
    /// Worker-bound inline operations.
    inline: A,
    /// Worker-bound labels operations.
    labels: L,
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<I>,
    M: WalkedModelServicePort<I>,
    A: InlineProseServicePort<I>,
    L: LabelsServicePort,
> WalkedProseService<I, V, M, A, L>
{
    /// Retain the selected inputs across files.
    pub(super) const fn new(instruments: I, view: V, model: M, inline: A, labels: L) -> Self {
        Self {
            instruments,
            view,
            model,
            inline,
            labels,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<I>,
    M: WalkedModelServicePort<I>,
    A: InlineProseServicePort<I>,
    L: LabelsServicePort,
> WalkedProseServicePort<I> for WalkedProseService<I, V, M, A, L>
{
    fn defines_rows(
        &self,
        document: SectionedFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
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
                let refinement = self.view.word(words, kind_name(Kind::Node(held)));
                match self.model.defined(&syntax, id) {
                    Defined::Section => {
                        self.inline.section_text(&syntax, id, text);
                        rows.write(DefinesRow {
                            id: self.view.node_cell(&syntax, id),
                            kind: DeclarationKind::Section,
                            refinement,
                            name: self.view.word(words, NameText::from(text.0.as_str())),
                            owner: self
                                .view
                                .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                            file: syntax.file,
                            span: self.view.span_at(&syntax, id),
                        });
                    }
                    Defined::Label(label) => rows.write(DefinesRow {
                        id: self.view.node_cell(&syntax, id),
                        kind: DeclarationKind::Label,
                        refinement,
                        name: self.view.word(words, NameText::from(label.0)),
                        owner: self
                            .view
                            .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, id),
                    }),
                    Defined::Nothing => {}
                }
            }
        }
        let html = Kind::Node(Node::Html);
        let ids = syntax.table.ids_of_kind(kind_bits(html));
        if !ids.is_empty() {
            let refinement = self.view.word(words, kind_name(html));
            let spans = ids.iter().map(|&id| HtmlSpan {
                id,
                html: HtmlText(<&str>::from(self.view.written(&syntax, id))),
            });
            self.labels.visit_anchors(spans, rows, |rows, id, anchor| {
                rows.write(DefinesRow {
                    id: self.view.node_cell(&syntax, id),
                    kind: DeclarationKind::Label,
                    refinement,
                    name: self.view.word(words, NameText::from(anchor.0)),
                    owner: self
                        .view
                        .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                });
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn prose_rows(
        &self,
        document: SectionedFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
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
        self.inline.visit_runs(&syntax, text, |id, text| {
            rows.write(ProseRow {
                id: self.view.node_cell(&syntax, id),
                owner: self
                    .view
                    .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                text: self.view.word(words, NameText::from(text.0.as_str())),
                file: syntax.file,
                span: self.view.span_at(&syntax, id),
            });
        });
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: MarkdownSyntax<'_, I>,
        text: &mut RowText,
        words: &mut ryo_language::Dictionary<I>,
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
                    occurrence: self.view.node_cell(&syntax, id),
                    owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                    value: self.view.word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    import: Flag::Lowered,
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn code_text(&self, syntax: &MarkdownSyntax<'_, I>, at: Position, out: &mut RowText) {
        out.0.clear();
        if self.view.kind(syntax, at) == Kind::Node(Node::InlineCode) {
            if let Some(text) = self.view.decoded(syntax, at) {
                out.0.push_str(<&str>::from(text));
            }
        } else {
            for child in self.view.children(syntax, at) {
                if self.view.kind(syntax, child) == Kind::Token(Token::CodeFlowValue)
                    && let Some(text) = self.view.decoded(syntax, child)
                {
                    out.0.push_str(<&str>::from(text));
                }
            }
        }
    }
}
