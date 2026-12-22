//! Write decoded strings with their owners and import roles.
use super::interface::StringLiteralsServicePort;
use super::types::StringToken;
use crate::domain::fact_extraction::constants::PATH_ATTRIBUTE;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Containment;
use crate::domain::syntax::types::DecodedLiteral;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

use crate::domain::file_view::types::RustTree;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use ryo_language::StringLiteralRow;

/// Rust string literals and their worker-bound policies.
#[derive(Clone)]
pub(super) struct StringLiteralsService<I, V, E, C, S, A> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    columns: E,
    /// Catalog cell encoder.
    cells: C,
    /// Lexical scopes and owners.
    scopes: S,
    /// Syntax navigation selected by the worker.
    navigation: A,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    S: ScopesServicePort,
    A: NavigationServicePort,
> StringLiteralsService<I, V, E, C, S, A>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        columns: E,
        cells: C,
        scopes: S,
        navigation: A,
    ) -> Self {
        Self {
            instruments,
            view,
            columns,
            cells,
            scopes,
            navigation,
        }
    }
    /// Detect strings used as module specifiers.
    fn specifier(&self, tree: &RustTree<'_>, at: Position) -> Flag {
        let meta = self.navigation.parent(tree, at);
        let loads = self.navigation.kind(tree, meta) == Kind::Node(Node::KeyValueMeta)
            && matches!(
                self.navigation.child(tree, meta, Kind::Node(Node::Path)),
                FoundPosition::Found(path)
                    if <&str>::from(NameText::from(SymbolText::from((
                        tree.source,
                        self.navigation.start(tree, path),
                        self.navigation.end(tree, path),
                    )))) == PATH_ATTRIBUTE
            );
        if loads { Flag::Raised } else { Flag::Lowered }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    S: ScopesServicePort,
    A: NavigationServicePort,
> StringLiteralsServicePort for StringLiteralsService<I, V, E, C, S, A>
{
    fn string_literal_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow> {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(StringLiteralsService.string_literal_rows)
        )));
        let tree = &file.tree;
        let buffer = &mut file.model.literal;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Literal)),
            syntax_types::kind_bits(Kind::Token(Token::String)),
        ];
        self.view
            .visited(tree.elements, VisitScope::WithExpansions)
            .filter_map(move |at| {
                let _span = &span;
                if !wanted.contains(&self.columns.kind_at(tree.elements, at)) {
                    return None;
                }
                let StringToken::Token(string) = self.string_token(tree, at) else {
                    return None;
                };
                let DecodedLiteral::Value(decoded) =
                    self.columns
                        .decoded(tree.elements, tree.source, string, buffer)
                else {
                    return None;
                };
                let owner = self.scopes.owner(tree, at);
                Some(StringLiteralRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    owner,
                    value: self.view.word(words, NameText::from(decoded.0.as_ref())),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, at),
                        end: self.navigation.end(tree, at),
                    },
                    import: self.specifier(tree, at),
                })
            })
    }
    fn string_token(&self, tree: &RustTree<'_>, at: Position) -> StringToken {
        let written = self.navigation.kind(tree, at);
        if written == Kind::Node(Node::Literal) {
            return match self.navigation.child(tree, at, Kind::Token(Token::String)) {
                FoundPosition::Found(position) => StringToken::Token(position),
                FoundPosition::Absent => StringToken::Absent,
            };
        }
        if written != Kind::Token(Token::String) {
            return StringToken::Absent;
        }
        let holder = self.navigation.kind(tree, self.navigation.parent(tree, at));
        let read = holder == Kind::Node(Node::CfgAtom)
            || holder == Kind::Node(Node::Abi)
            || (holder == Kind::Node(Node::TokenTree)
                && self.navigation.is_inside(tree, at, Kind::Node(Node::Attr))
                    == Containment::Inside);
        if read {
            StringToken::Token(at)
        } else {
            StringToken::Absent
        }
    }
}
