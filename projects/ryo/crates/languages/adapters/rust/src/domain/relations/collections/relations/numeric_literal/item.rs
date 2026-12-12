//! The `numeric_literal` relation of the language: the kind and value of each numeric literal, never its spelling; one in the
//! arguments of a standard macro whose arguments are expressions is read there too. A sign is not part of the literal.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::interface::NumericLiterals as _;
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::numeric_literals::types::LiteralNumber;
use crate::domain::syntax::constants::NUMBER_UNREAD;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Missing, NumericLiteral, NumericLiteralRow, ReportText, Rows, SymbolTable as _,
    SymbolTableService,
};

/// The reader implementing the `numeric_literal` relation's rows.
pub(crate) struct NumericLiteralItem;

impl RustFill for NumericLiteralItem {
    type Relation = NumericLiteral;

    ryo_language::fills! {
        method NumericLiteralItem;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary,
            rows: &mut impl Rows<NumericLiteralRow>,
        ) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let literal_kind = kind_bits(Kind::Node(Node::Literal));
            for at in FileViewService.visited(tree.elements, VisitScope::WithExpansions) {
                if ElementReadsService.kind_at(tree.elements, at) != literal_kind {
                    continue;
                }
                match NumericLiteralsService.stored(&tree, at) {
                    LiteralNumber::NotNumeric => {}
                    LiteralNumber::Unread => {
                        rows.partial(ReportText::from(NUMBER_UNREAD), Missing::Any);
                    }
                    LiteralNumber::Known { kind, value, exact } => {
                        let kind_sym = SymbolTableService.intern_derived(symbols, tree.source, kind);
                        let value_sym = SymbolTableService.intern_derived(symbols, tree.source, value);
                        rows.write(NumericLiteralRow {
                            id: CellsService.node_id(tree.file, at),
                            kind: FileViewService.cell(kind_sym, symbols, tree.source, words),
                            value: FileViewService.cell(value_sym, symbols, tree.source, words),
                            exact_digits: exact,
                            file: tree.file,
                            span: ByteSpan {
                                start: start(&tree, at),
                                end: end(&tree, at),
                            },
                        });
                    }
                }
            }
        }
    }
}
