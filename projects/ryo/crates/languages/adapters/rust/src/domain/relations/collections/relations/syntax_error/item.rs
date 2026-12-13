//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::constants::{INCOMPLETE_IMPACT, PARSE_PHASE, UNSPECIFIED_CODE};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{ChildOrdinal, Dictionary, NameText, Rows, SyntaxError, SyntaxErrorRow};

/// The reader implementing the `syntax_error` relation's rows.
pub(crate) struct SyntaxErrorItem;

impl RustFill for SyntaxErrorItem {
    type Relation = SyntaxError;
}

impl<I: ryo_language::Instruments, V: ReadFile, W> RustFillRows<SyntaxErrorItem>
    for FileViewService<I, V, W>
{
    ryo_language::fills! {
        method SyntaxErrorItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<SyntaxErrorRow>) {
            let FileParts { tree, symbols, .. } = view.split(file);
            let syntax = view.syntax();
            let root_kind = kind_bits(Kind::Node(Node::SourceFile));
            for at in view.visited(tree.elements, VisitScope::OwnOnly) {
                if view.element_kind(tree.elements, at) != root_kind {
                    continue;
                }
                if syntax.is_root(&tree, at) != Rootness::Root {
                    continue;
                }
                for (index, diagnostic) in view.file_diagnostics(tree.elements).enumerate() {
                    let number = ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX));
                    let phase = syntax.interned(
                        &tree,
                        symbols,
                        NameText::from(PARSE_PHASE),
                    );
                    let impact = syntax.interned(
                        &tree,
                        symbols,
                        NameText::from(INCOMPLETE_IMPACT),
                    );
                    let code = syntax.interned(
                        &tree,
                        symbols,
                        NameText::from(UNSPECIFIED_CODE),
                    );
                    let message = syntax.diagnostic_message(&tree, symbols, &diagnostic);
                    rows.write(SyntaxErrorRow {
                        id: syntax.diagnostic_id(&tree, number),
                        message: view.cell(message, symbols, tree.source, words),
                        phase: view.cell(phase, symbols, tree.source, words),
                        impact: view.cell(impact, symbols, tree.source, words),
                        code: view.cell(code, symbols, tree.source, words),
                        file: tree.file,
                        span: syntax.diagnostic_span(&diagnostic),
                    });
                }
            }
        }
    }
}
