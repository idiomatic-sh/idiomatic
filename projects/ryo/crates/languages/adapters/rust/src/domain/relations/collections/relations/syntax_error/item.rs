//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{INCOMPLETE_IMPACT, PARSE_PHASE, UNSPECIFIED_CODE};
use crate::domain::syntax::service::{
    diagnostic_id, diagnostic_message, diagnostic_span, is_root, kind_bits,
};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{
    ChildOrdinal, Dictionary, ElementReads as _, ElementReadsService, NameText, Rows,
    SymbolTable as _, SymbolTableService, SyntaxError, SyntaxErrorRow,
};

/// The reader implementing the `syntax_error` relation's rows.
pub(crate) struct SyntaxErrorItem;

impl RustFill for SyntaxErrorItem {
    type Relation = SyntaxError;

    ryo_language::fills! {
        method SyntaxErrorItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<SyntaxErrorRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let root_kind = kind_bits(Kind::Node(Node::SourceFile));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != root_kind {
                    continue;
                }
                if is_root(&tree, at) != Rootness::Root {
                    continue;
                }
                for (index, diagnostic) in ElementReadsService.diagnostics(tree.elements).enumerate() {
                    let number = ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX));
                    let phase = SymbolTableService.intern_derived(
                        symbols,
                        tree.source,
                        NameText::from(PARSE_PHASE),
                    );
                    let impact = SymbolTableService.intern_derived(
                        symbols,
                        tree.source,
                        NameText::from(INCOMPLETE_IMPACT),
                    );
                    let code = SymbolTableService.intern_derived(
                        symbols,
                        tree.source,
                        NameText::from(UNSPECIFIED_CODE),
                    );
                    let message = diagnostic_message(&tree, symbols, &diagnostic);
                    rows.write(SyntaxErrorRow {
                        id: diagnostic_id(&tree, number),
                        message: FileViewService.cell(message, symbols, tree.source, words),
                        phase: FileViewService.cell(phase, symbols, tree.source, words),
                        impact: FileViewService.cell(impact, symbols, tree.source, words),
                        code: FileViewService.cell(code, symbols, tree.source, words),
                        file: tree.file,
                        span: diagnostic_span(&diagnostic),
                    });
                }
            }
        }
    }
}
