//! Write decoded strings with their owners and import roles.

use super::interface::StringLiterals;
use crate::domain::fact_extraction::constants::PATH_ATTRIBUTE;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::{Containment, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, DecodedText, StringLiteralRow};
use ryo_language::{Position, Tree};

/// Write the `string_literal` relation using the reader and recorder chosen for this walk.
pub(crate) struct StringLiteralsService<V, I, L, S, T> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Decoded token text.
    decoded: L,
    /// Lexical ownership.
    scopes: S,
    /// Symbol table operations.
    symbols: T,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    L: ryo_language::Decoded,
    S: crate::domain::scopes::interface::ReadScopes,
    T: ryo_language::SymbolTable,
> StringLiteralsService<V, I, L, S, T>
{
    /// Whether the string supplies the source file of a module in a path attribute.
    fn specifier(&self, tree: &Tree<'_>, at: Position) -> ryo_language::Flag {
        let syntax = self.reader.syntax();
        let meta = syntax.parent(tree, at);
        let loads = syntax.kind(tree, meta) == Kind::Node(Node::KeyValueMeta)
            && syntax
                .child(tree, meta, Kind::Node(Node::Path))
                .is_some_and(|path| {
                    <&str>::from(
                        tree.source
                            .row_text(syntax.start(tree, path), syntax.end(tree, path)),
                    ) == PATH_ATTRIBUTE
                });
        if loads {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(reader: V, instruments: I, decoded: L, scopes: S, symbols: T) -> Self {
        Self {
            reader,
            instruments,
            decoded,
            scopes,
            symbols,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    L: ryo_language::Decoded,
    S: crate::domain::scopes::interface::ReadScopes,
    T: ryo_language::SymbolTable,
> StringLiterals for StringLiteralsService<V, I, L, S, T>
{
    fn string_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<StringLiteralRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(StringLiteralsService.string_literal_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax.kind_bits(Kind::Node(Node::Literal)),
            syntax.kind_bits(Kind::Token(Token::String)),
        ];
        for at in self
            .reader
            .visited(tree.elements, VisitScope::WithExpansions)
        {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            let Some(string) = self.string_token(&tree, at) else {
                continue;
            };
            let DecodedText::Text(decoded) = self.decoded.decoded_at(tree.elements, string) else {
                continue;
            };
            let value = self.symbols.intern_derived(symbols, tree.source, decoded);
            let owner = self.scopes.owner(&tree, at);
            rows.write(StringLiteralRow {
                occurrence: syntax.node_id(&tree, at),
                owner: self.reader.cell(owner, symbols, tree.source, words),
                value: self.reader.cell(value, symbols, tree.source, words),
                file: tree.file,
                span: ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
                import: self.specifier(&tree, at),
            });
        }
        self.instruments.leave(start_point, &[]);
    }

    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        let syntax = self.reader.syntax();
        let written = syntax.kind(tree, at);
        if written == Kind::Node(Node::Literal) {
            return syntax.child(tree, at, Kind::Token(Token::String));
        }
        if written != Kind::Token(Token::String) {
            return None;
        }
        let holder = syntax.kind(tree, syntax.parent(tree, at));
        let read = holder == Kind::Node(Node::CfgAtom)
            || holder == Kind::Node(Node::Abi)
            || (holder == Kind::Node(Node::TokenTree)
                && syntax.is_inside(tree, at, Kind::Node(Node::Attr)) == Containment::Inside);
        read.then_some(at)
    }
}
