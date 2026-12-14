//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{INCOMPLETE_IMPACT, PARSE_PHASE, UNSPECIFIED_CODE};
use crate::domain::syntax::service::{
    diagnostic_id, diagnostic_message, diagnostic_span, is_root, kind_bits,
};
use crate::domain::syntax::types::{Kind, Rootness};
use ryo_language::{
    ChildOrdinal, Dictionary, ElementReads, FillItem, NameText, Rows, SyntaxError, SyntaxErrorRow,
};

/// The reader implementing the `syntax_error` relation's rows.
pub(crate) struct SyntaxErrorItem<I, V, E> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Traversal and dictionary access for this file.
    view: V,
    /// Read syntax elements.
    elements: E,
}

impl<I, V, E> SyntaxErrorItem<I, V, E> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, view: V, elements: E) -> Self {
        Self {
            instruments,
            view,
            elements,
        }
    }
}

impl<I: ryo_language::Instruments, V: FileViewServicePort, E: ElementReads> FillItem
    for SyntaxErrorItem<I, V, E>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = SyntaxError;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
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
                let FileParts { tree, symbols, .. } = FileParts::from(file);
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
                        let phase = self.view.intern_derived(
                            symbols,
                            tree.source,
                            NameText::from(PARSE_PHASE),
                        );
                        let impact = self.view.intern_derived(
                            symbols,
                            tree.source,
                            NameText::from(INCOMPLETE_IMPACT),
                        );
                        let code = self.view.intern_derived(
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
