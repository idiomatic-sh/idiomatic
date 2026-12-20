//! The `walked_prose` service: reads the text of a run of a walked document, and the code a block or a span holds,
//! and streams the requested rows in document order. A run is a paragraph, the title of a heading, a cell of a table, or the text an item of a list holds itself.
//! Its markup is joined away, its code, math and raw HTML are masked by a space, a break is a space, and the white space between
//! words is one space.
use super::interface::WalkedProseServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    MarkdownDecodedText, MarkdownSyntax, RowText, SectionedFile,
};
use crate::domain::inline_prose::interface::InlineProseServicePort;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Defined, HtmlSpan, HtmlText, LabelText};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::DeclarationKind;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ProseRow;
use ryo_language::StringLiteralRow;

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
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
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
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    M: WalkedModelServicePort<I>,
    A: InlineProseServicePort<I>,
    L: LabelsServicePort,
> WalkedProseServicePort<I> for WalkedProseService<I, V, M, A, L>
{
    fn defines_rows<'a>(
        &'a self,
        document: SectionedFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = DefinesRow> + 'a {
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = document;
        let ordinary = [Node::Heading, Node::FootnoteDefinition, Node::Definition]
            .into_iter()
            .flat_map(move |held| {
                syntax.table[syntax_types::kind_bits(Kind::Node(held))]
                    .iter()
                    .copied()
                    .map(move |id| (held, id, self.model.defined(&syntax, id)))
            });
        let html = Kind::Node(Node::Html);
        let anchors = syntax.table[syntax_types::kind_bits(html)]
            .iter()
            .copied()
            .flat_map(move |id| {
                let span = HtmlSpan {
                    id,
                    html: HtmlText(<&str>::from(self.view.written(&syntax, id))),
                };
                let mut labels = self.labels.visit_anchors(span).peekable();
                // Even an unnamed HTML occurrence interns the grammar refinement.
                let unnamed = labels
                    .peek()
                    .is_none()
                    .then_some((Node::Html, id, Defined::Nothing));
                unnamed.into_iter().chain(labels.map(|anchor| {
                    (
                        Node::Html,
                        anchor.id,
                        Defined::Label(LabelText(anchor.name.0)),
                    )
                }))
            });
        let mut html_refinement = None;
        let rows = ordinary
            .chain(anchors)
            .filter_map(move |(held, id, definition)| {
                let refinement = if held == Node::Html {
                    *html_refinement
                        .get_or_insert_with(|| self.view.word(words, syntax_types::kind_name(html)))
                } else {
                    self.view
                        .word(words, syntax_types::kind_name(Kind::Node(held)))
                };
                let (kind, name) = match definition {
                    Defined::Section => {
                        self.inline.section_text(&syntax, id, text);
                        (
                            DeclarationKind::Section,
                            self.view.word(words, NameText::from(text.0.as_str())),
                        )
                    }
                    Defined::Label(label) => (
                        DeclarationKind::Label,
                        self.view.word(words, NameText::from(label.0)),
                    ),
                    Defined::Nothing => return None,
                };
                Some(DefinesRow {
                    id: self.view.node_cell(&syntax, id),
                    kind,
                    refinement,
                    name,
                    owner: self
                        .view
                        .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                })
            });
        self.instruments.measure_pulls(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.defines_rows)
            )),
            rows,
        )
    }
    fn prose_rows<'a>(
        &'a self,
        document: SectionedFile<'a>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ProseRow> + 'a {
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = document;
        let rows = self.inline.visit_runs(syntax).map(move |id| {
            self.inline.run_text(&syntax, id, text);
            ProseRow {
                id: self.view.node_cell(&syntax, id),
                owner: self
                    .view
                    .node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                text: self.view.word(words, NameText::from(text.0.as_str())),
                file: syntax.file,
                span: self.view.span_at(&syntax, id),
            }
        });
        self.instruments.measure_pulls(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.prose_rows)
            )),
            rows,
        )
    }
    fn string_literal_rows<'a>(
        &'a self,
        syntax: MarkdownSyntax<'a>,
        text: &'a mut RowText,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow> + 'a {
        let rows = [Node::InlineCode, Node::Code]
            .into_iter()
            .flat_map(move |held| {
                syntax.table[syntax_types::kind_bits(Kind::Node(held))]
                    .iter()
                    .copied()
            })
            .map(move |id| {
                self.code_text(&syntax, id, text);
                StringLiteralRow {
                    occurrence: self.view.node_cell(&syntax, id),
                    owner: self.view.node_cell(&syntax, self.view.parent(&syntax, id)),
                    value: self.view.word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: self.view.span_at(&syntax, id),
                    import: Flag::Lowered,
                }
            });
        self.instruments.measure_pulls(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkedProseService.string_literal_rows)
            )),
            rows,
        )
    }
    fn code_text(&self, syntax: &MarkdownSyntax<'_>, at: Position, out: &mut RowText) {
        out.0.clear();
        if self.view.kind(syntax, at) == Kind::Node(Node::InlineCode) {
            if let MarkdownDecodedText::Recorded(text) = self.view.decoded(syntax, at) {
                out.0.push_str(<&str>::from(text));
            }
        } else {
            for child in self.view.children(syntax, at) {
                if self.view.kind(syntax, child) == Kind::Token(Token::CodeFlowValue)
                    && let MarkdownDecodedText::Recorded(text) = self.view.decoded(syntax, child)
                {
                    out.0.push_str(<&str>::from(text));
                }
            }
        }
    }
}
