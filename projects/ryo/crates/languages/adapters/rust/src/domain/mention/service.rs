//! Implementation of the `mention` named relation filler.

use super::interface::Mention;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::{interface::Syntax as _, service::kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Cells, Dictionary, ElementReads, FileRows, TableFill, Value};

/// Fills the named mention relation for one walked Rust file.
#[derive(Debug)]
pub(crate) struct MentionService<I, V, E, C, S> {
    /// Split a walked file and traverse its elements.
    view: V,
    /// Read identifiers and source offsets.
    elements: E,
    /// Encode mention columns.
    cells: C,
    /// Find the owner of each mention.
    scopes: S,
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: ryo_language::Instruments, V, E, C, S> MentionService<I, V, E, C, S> {
    /// Binds the measuring kit once at provider construction.
    #[must_use = "returns the mention reader"]
    pub(crate) const fn new(view: V, elements: E, cells: C, scopes: S, instruments: I) -> Self {
        Self {
            view,
            elements,
            cells,
            scopes,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, V: FileView, E: ElementReads, C: Cells, S: Scopes> Mention
    for MentionService<I, V, E, C, S>
{
    fn fill(
        &self,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(MentionService.fill)
            )));
        let mut occurrence_col = sink.take();
        let mut owner_col = sink.take();
        let mut target_col = sink.take();
        let mut file_col = sink.take();
        let mut span_col = sink.take();

        let FileParts {
            tree: owned,
            symbols,
            ..
        } = self.view.split(file);
        let tree = &owned;
        let ident_kind = kind_bits(Kind::Token(Token::Ident));
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if self.elements.kind_at(tree.elements, at) != ident_kind {
                continue;
            }
            if self
                .elements
                .kind(tree, self.elements.parent_at(tree.elements, at))
                != Kind::Node(Node::TokenTree)
            {
                continue;
            }
            let occurrence = self.cells.node_id(tree.file, at);
            let enclosing = self.scopes.owner(tree, at);
            let raw_target = self.elements.text_at(tree.elements, at);
            let target = self.view.cell(raw_target, symbols, tree.source, words);
            let span = ByteSpan {
                start: self.elements.start_at(tree.elements, at),
                end: self.elements.end_at(tree.elements, at),
            };
            occurrence_col.push(self.cells.to_bits(Value::Node(occurrence)));
            owner_col.push(self.cells.to_bits(Value::Node(enclosing)));
            target_col.push(self.cells.to_bits(Value::Symbol(target)));
            file_col.push(self.cells.to_bits(Value::File(tree.file)));
            span_col.push(self.cells.to_bits(Value::Span(span)));
        }

        sink.column(occurrence_col);
        sink.column(owner_col);
        sink.column(target_col);
        sink.column(file_col);
        sink.column(span_col);
        self.instruments.leave(start, &[]);
        FileRows::Complete
    }
}
