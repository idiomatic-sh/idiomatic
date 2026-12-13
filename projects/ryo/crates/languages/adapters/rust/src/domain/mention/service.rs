//! Implementation of the `mention` named relation filler.

use super::interface::Mention;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{kind, kind_bits, parent};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    FileRows, TableFill, Value,
};

/// Fills the named mention relation for one walked Rust file.
#[derive(Debug)]
pub(crate) struct MentionService<I> {
    /// The provider's measuring kit.
    instruments: I,
}

impl<I> MentionService<I> {
    /// Binds the measuring kit once at provider construction.
    #[must_use = "returns the mention reader"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Mention for MentionService<I> {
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
        } = FileViewService.split(file);
        let tree = &owned;
        let ident_kind = kind_bits(Kind::Token(Token::Ident));
        for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
            if ElementReadsService.kind_at(tree.elements, at) != ident_kind {
                continue;
            }
            if kind(tree, parent(tree, at)) != Kind::Node(Node::TokenTree) {
                continue;
            }
            let occurrence = CellsService.node_id(tree.file, at);
            let enclosing = ScopesService.owner(tree, at);
            let raw_target = ElementReadsService.text_at(tree.elements, at);
            let target = FileViewService.cell(raw_target, symbols, tree.source, words);
            let span = ByteSpan {
                start: ElementReadsService.start_at(tree.elements, at),
                end: ElementReadsService.end_at(tree.elements, at),
            };
            occurrence_col.push(CellsService.to_bits(Value::Node(occurrence)));
            owner_col.push(CellsService.to_bits(Value::Node(enclosing)));
            target_col.push(CellsService.to_bits(Value::Symbol(target)));
            file_col.push(CellsService.to_bits(Value::File(tree.file)));
            span_col.push(CellsService.to_bits(Value::Span(span)));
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
