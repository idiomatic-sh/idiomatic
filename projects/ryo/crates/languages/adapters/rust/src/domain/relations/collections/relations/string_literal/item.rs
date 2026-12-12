//! The `string_literal` relation of the language: a string literal with its escapes read, in its place; one in the arguments of a
//! standard macro whose arguments are expressions is read there too, and so is a string written on its own in an attribute's
//! arguments, a `cfg` predicate or an ABI. The file a `#[path = "…"]` names is an import specifier.

use crate::domain::fact_extraction::interface::FactExtraction as _;
use crate::domain::fact_extraction::service::FactExtractionService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::string_literals::interface::StringLiterals as _;
use crate::domain::string_literals::service::StringLiteralsService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Decoded as _, DecodedService, DecodedText, Dictionary,
    ElementReads as _, ElementReadsService, Rows, StringLiteral, StringLiteralRow,
    SymbolTable as _, SymbolTableService,
};

/// The reader implementing the `string_literal` relation's rows.
pub(crate) struct StringLiteralItem;

impl RustFill for StringLiteralItem {
    type Relation = StringLiteral;

    ryo_language::fills! {
        method StringLiteralItem;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary,
            rows: &mut impl Rows<StringLiteralRow>,
        ) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Literal)),
                kind_bits(Kind::Token(Token::String)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::WithExpansions) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                let Some(string) = StringLiteralsService.string_token(&tree, at) else {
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
                    owner: FileViewService.cell(owner, symbols, tree.source, words),
                    value: FileViewService.cell(value, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, at),
                        end: end(&tree, at),
                    },
                    import: FactExtractionService.specifier(&tree, at),
                });
            }
        }
    }
}
