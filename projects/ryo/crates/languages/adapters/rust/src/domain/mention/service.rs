//! Implementation of the `mention` named relation filler.
use super::interface::MentionServicePort;
use super::types::RustMention;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::RustFile;
use crate::domain::file_view::types::VisitScope;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::spelling::types::RustSpelling;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Element};

use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;

use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use ryo_language::Value;

/// Fills the named mention relation for one walked Rust file.
#[derive(Debug)]
pub(super) struct MentionService<I, V, E, C, S> {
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

impl<I: Instruments, V, E, C, S> MentionService<I, V, E, C, S> {
    /// Binds the measuring kit once at provider construction.
    #[must_use = "returns the mention reader"]
    pub(super) const fn new(view: V, elements: E, cells: C, scopes: S, instruments: I) -> Self {
        Self {
            view,
            elements,
            cells,
            scopes,
            instruments,
        }
    }
}

impl<I: Instruments, V: FileViewServicePort, E: Columns, C: Cells, S: ScopesServicePort>
    MentionServicePort for MentionService<I, V, E, C, S>
{
    fn fill(
        &self,
        file: &mut RustFile<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = RustMention> {
        let span_guard = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(MentionService.fill)
        )));
        let FileParts {
            tree: owned,
            symbols,
            ..
        } = self.view.split(file);
        let tree = owned;
        let ident_kind = syntax_types::kind_bits(Kind::Token(Token::Ident));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span_guard;
                if self.elements.kind_at(tree.elements, at) != ident_kind {
                    return None;
                }
                let parent = self.elements.parent_at(tree.elements, at);
                if syntax_types::kind_of(self.elements.kind_at(tree.elements, parent))
                    != Kind::Node(Node::TokenTree)
                {
                    return None;
                }
                let occurrence = self.cells.node_id(tree.file, at);
                let enclosing = self.scopes.owner(&tree, at);
                let raw_target = RustSpelling::Source(Element::from((tree.elements, at)).span);
                let target = self.view.cell(raw_target, symbols, tree.source, words);
                let span = ByteSpan {
                    start: self.elements.start_at(tree.elements, at),
                    end: self.elements.end_at(tree.elements, at),
                };
                Some(RustMention {
                    occurrence: self.cells.to_bits(Value::Node(occurrence)),
                    owner: self.cells.to_bits(Value::Node(enclosing)),
                    target: self.cells.to_bits(Value::Symbol(target)),
                    file: self.cells.to_bits(Value::File(tree.file)),
                    span: self.cells.to_bits(Value::Span(span)),
                })
            })
    }
}
