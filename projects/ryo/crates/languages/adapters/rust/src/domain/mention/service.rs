//! Implementation of the `mention` named relation filler.

use super::interface::Mention;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::scopes::interface::ReadScopes;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Dictionary, FileRows, TableFill, Value};

/// Fills the named mention relation for one walked Rust file.
#[derive(Debug)]
pub(crate) struct MentionService<I, V, S> {
    /// Split a walked file and traverse its elements.
    view: V,
    /// Find the owner of each mention.
    scopes: S,
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: ryo_language::Instruments, V, S> MentionService<I, V, S> {
    /// Binds the measuring kit once at provider construction.
    #[must_use = "returns the mention reader"]
    pub(crate) const fn new(view: V, scopes: S, instruments: I) -> Self {
        Self {
            view,
            scopes,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, V: ReadFile, S: ReadScopes> Mention for MentionService<I, V, S> {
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
        let syntax = self.view.syntax();
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if syntax.kind(tree, at) != Kind::Token(Token::Ident) {
                continue;
            }
            let parent = syntax.parent(tree, at);
            if syntax.kind(tree, parent) != Kind::Node(Node::TokenTree) {
                continue;
            }
            let occurrence = syntax.node_id(tree, at);
            let enclosing = self.scopes.owner(tree, at);
            let raw_target = syntax.text(tree, at);
            let target = self.view.cell(raw_target, symbols, tree.source, words);
            let span = self.view.element_span(tree.elements, at);
            occurrence_col.push(syntax.to_bits(Value::Node(occurrence)));
            owner_col.push(syntax.to_bits(Value::Node(enclosing)));
            target_col.push(syntax.to_bits(Value::Symbol(target)));
            file_col.push(syntax.to_bits(Value::File(tree.file)));
            span_col.push(syntax.to_bits(Value::Span(span)));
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
