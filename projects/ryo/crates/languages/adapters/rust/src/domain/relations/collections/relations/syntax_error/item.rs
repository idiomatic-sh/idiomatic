//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::interface::{FileViewServicePort, RustFill};
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{INCOMPLETE_IMPACT, PARSE_PHASE, UNSPECIFIED_CODE};
use crate::domain::syntax::service::{
    diagnostic_id, diagnostic_message, diagnostic_span, is_root, kind_bits,
};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{
    ChildOrdinal, Dictionary, ElementReads, NameText, Rows, SymbolTable, SyntaxError,
    SyntaxErrorRow,
};

/// The reader implementing the `syntax_error` relation's rows.
pub(crate) struct SyntaxErrorItem<I, V, E, S> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Traversal and dictionary access for this file.
    view: V,
    /// Read syntax elements.
    elements: E,
    /// Intern diagnostic text.
    symbols: S,
}

impl<I, V, E, S> SyntaxErrorItem<I, V, E, S> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, view: V, elements: E, symbols: S) -> Self {
        Self {
            instruments,
            view,
            elements,
            symbols,
        }
    }
}

impl<I: ryo_language::Instruments, V: FileViewServicePort, E: ElementReads, S: SymbolTable> RustFill
    for SyntaxErrorItem<I, V, E, S>
{
    type Relation = SyntaxError;

    fn fill(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxErrorItem.fill)
            )),
            &[],
            || {
                let FileParts { tree, symbols, .. } = file;
                let root_kind = kind_bits(Kind::Node(Node::SourceFile));
                for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
                    if self.elements.kind_at(tree.elements, at) != root_kind {
                        continue;
                    }
                    if is_root(&tree, at) != Rootness::Root {
                        continue;
                    }
                    for (index, diagnostic) in self.elements.diagnostics(tree.elements).enumerate()
                    {
                        let number = ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX));
                        let phase = self.symbols.intern_derived(
                            symbols,
                            tree.source,
                            NameText::from(PARSE_PHASE),
                        );
                        let impact = self.symbols.intern_derived(
                            symbols,
                            tree.source,
                            NameText::from(INCOMPLETE_IMPACT),
                        );
                        let code = self.symbols.intern_derived(
                            symbols,
                            tree.source,
                            NameText::from(UNSPECIFIED_CODE),
                        );
                        let message = diagnostic_message(&tree, symbols, &diagnostic);
                        rows.write(SyntaxErrorRow {
                            id: diagnostic_id(&tree, number),
                            message: self.view.cell(message, symbols, tree.source, words),
                            phase: self.view.cell(phase, symbols, tree.source, words),
                            impact: self.view.cell(impact, symbols, tree.source, words),
                            code: self.view.cell(code, symbols, tree.source, words),
                            file: tree.file,
                            span: diagnostic_span(&diagnostic),
                        });
                    }
                }
            },
        );
    }
}
