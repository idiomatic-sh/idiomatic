//! Write decoded strings with their owners and import roles.

use super::interface::StringLiterals;
use crate::domain::fact_extraction::constants::PATH_ATTRIBUTE;
use crate::domain::file_view::interface::ReadFile as _;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{child, end, is_inside, kind, kind_bits, parent, start};
use crate::domain::syntax::types::{Containment, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Decoded as _, DecodedService, DecodedText,
    ElementReads as _, StringLiteralRow, SymbolTable as _, SymbolTableService,
};
use ryo_language::{Position, Tree};

/// Reads string literal rows for one requested file.
#[derive(Debug)]
pub(crate) struct StringLiteralsService<'i, I> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
}

impl<'i, I> StringLiteralsService<'i, I> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> StringLiterals for StringLiteralsService<'_, I> {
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
        for at in
            ryo_language::ElementReadsService.visited(tree.elements, VisitScope::WithExpansions)
        {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            let Some(string) = self.string_token(&tree, at) else {
                continue;
            };
            let DecodedText::Text(decoded) = DecodedService.decoded_at(tree.elements, string)
            else {
                continue;
            };
            let value = SymbolTableService.intern_derived(symbols, tree.source, decoded);
            let owner = ScopesService.owner(&tree, at);
            rows.write(StringLiteralRow {
                occurrence: CellsService.node_id(tree.file, at),
                owner: ryo_language::ElementReadsService.cell(owner, symbols, tree.source, words),
                value: ryo_language::ElementReadsService.cell(value, symbols, tree.source, words),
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
