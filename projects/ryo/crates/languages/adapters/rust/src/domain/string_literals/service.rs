//! Write decoded strings with their owners and import roles.

use super::interface::StringLiteralsServicePort;
use crate::domain::fact_extraction::constants::PATH_ATTRIBUTE;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{child, end, is_inside, kind, kind_bits, parent, start};
use crate::domain::syntax::types::{Containment, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Decoded, DecodedText, StringLiteralRow};
use ryo_language::{Position, Tree};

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

impl<I: ryo_language::Instruments, V, E, C, S, D> StringLiteralsService<I, V, E, C, S, D> {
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
    I: ryo_language::Instruments,
    V: FileViewServicePort,
    E: ryo_language::ElementReads,
    C: ryo_language::Cells,
    S: crate::domain::scopes::interface::Scopes,
    D: Decoded,
> StringLiteralsServicePort for StringLiteralsService<I, V, E, C, S, D>
{
    fn string_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StringLiteralsService.string_literal_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Literal)),
            kind_bits(Kind::Token(Token::String)),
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
                    start: start(&tree, at),
                    end: end(&tree, at),
                },
                import: specifier(&tree, at),
            });
        }
        self.instruments.leave(start_point, &[]);
    }

    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        let written = kind(tree, at);
        if written == Kind::Node(Node::Literal) {
            return child(tree, at, Kind::Token(Token::String));
        }
        if written != Kind::Token(Token::String) {
            return None;
        }
        let holder = kind(tree, parent(tree, at));
        let read = holder == Kind::Node(Node::CfgAtom)
            || holder == Kind::Node(Node::Abi)
            || (holder == Kind::Node(Node::TokenTree)
                && is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside);
        read.then_some(at)
    }
}

/// Whether the string supplies the source file of a module in a path attribute.
fn specifier(tree: &Tree<'_>, at: Position) -> ryo_language::Flag {
    let meta = parent(tree, at);
    let loads = kind(tree, meta) == Kind::Node(Node::KeyValueMeta)
        && child(tree, meta, Kind::Node(Node::Path)).is_some_and(|path| {
            <&str>::from(tree.source.row_text(start(tree, path), end(tree, path))) == PATH_ATTRIBUTE
        });
    if loads {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}
