//! Write decoded strings with their owners and import roles.
use super::interface::StringLiteralsServicePort;
use crate::domain::fact_extraction::constants::PATH_ATTRIBUTE;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::{Containment, Kind};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, Decoded, DecodedText, Dictionary, ElementReads, Flag, Instruments, PointName,
    Position, Rows, StringLiteralRow, Tree,
};

/// Reads string literal rows for one requested file.
#[derive(Debug)]
pub(super) struct StringLiteralsService<I, V, E, C, S, D> {
    /// Kit selected when linking the provider.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read visited syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Find the lexical owner.
    scopes: S,
    /// Decode stored text with the syntax worker’s policy.
    decoded: D,
}

impl<I: Instruments, V, E, C, S, D> StringLiteralsService<I, V, E, C, S, D> {
    /// Bind the worker kit and file access once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        scopes: S,
        decoded: D,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            scopes,
            decoded,
        }
    }
}

impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    S: ScopesServicePort,
    D: Decoded,
> StringLiteralsServicePort for StringLiteralsService<I, V, E, C, S, D>
{
    fn string_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<StringLiteralRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StringLiteralsService.string_literal_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Literal)),
            syntax_types::kind_bits(Kind::Token(Token::String)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::WithExpansions) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            let Some(string) = self.string_token(&tree, at) else {
                continue;
            };
            let DecodedText::Text(decoded) = self.decoded.decoded_at(tree.elements, string) else {
                continue;
            };
            let value = self.view.intern_derived(symbols, tree.source, decoded);
            let owner = self.scopes.owner(&tree, at);
            rows.write(StringLiteralRow {
                occurrence: self.cells.node_id(tree.file, at),
                owner,
                value: self.view.cell(value, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: syntax::start(&tree, at),
                    end: syntax::end(&tree, at),
                },
                import: specifier(&tree, at),
            });
        }
        self.instruments.leave(start_point, &[]);
    }

    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        let written = syntax::kind(tree, at);
        if written == Kind::Node(Node::Literal) {
            return syntax::child(tree, at, Kind::Token(Token::String));
        }
        if written != Kind::Token(Token::String) {
            return None;
        }
        let holder = syntax::kind(tree, syntax::parent(tree, at));
        let read = holder == Kind::Node(Node::CfgAtom)
            || holder == Kind::Node(Node::Abi)
            || (holder == Kind::Node(Node::TokenTree)
                && syntax::is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside);
        read.then_some(at)
    }
}

/// Whether the string supplies the source file of a module in a path attribute.
fn specifier(tree: &Tree<'_>, at: Position) -> Flag {
    let meta = syntax::parent(tree, at);
    let loads = syntax::kind(tree, meta) == Kind::Node(Node::KeyValueMeta)
        && syntax::child(tree, meta, Kind::Node(Node::Path)).is_some_and(|path| {
            <&str>::from(
                tree.source
                    .row_text(syntax::start(tree, path), syntax::end(tree, path)),
            ) == PATH_ATTRIBUTE
        });
    if loads { Flag::Raised } else { Flag::Lowered }
}
