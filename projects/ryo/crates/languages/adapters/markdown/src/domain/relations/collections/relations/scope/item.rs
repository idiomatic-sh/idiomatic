//! The `scope` relation of the language: the document, which encloses itself, and a section under the section that holds it, the
//! document's for the outermost, as far as the next heading as shallow or shallower.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{MarkdownFile, SectionedFile};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::{HeadingScope, Scoped};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, kind_bits};
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::{ByteSpan, Scope, ScopeRow};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ScopeItem<I, V, M, S> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
    /// Worker-bound model operations.
    model: M,
    /// Worker-bound scopes operations.
    scopes: S,
}

impl<I, V, M, S> ScopeItem<I, V, M, S> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V, model: M, scopes: S) -> Self {
        Self {
            instruments,
            view,
            model,
            scopes,
        }
    }
}

impl<I, V, M, S> FillItem for ScopeItem<I, V, M, S>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    M: WalkedModelServicePort<I>,
    S: ModelServicePort,
{
    type Instruments = I;
    type Relation = Scope;
    type File<'a> = MarkdownFile<'a>;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let SectionedFile {
                sections,
                syntax,
                ..
            } = self.model.sectioned(file);
            let roots = &syntax.table[kind_bits(Kind::Node(Node::Root))];
            let headings = &syntax.table[kind_bits(Kind::Node(Node::Heading))];
            for HeadingScope { id, scope } in self.scopes.visit_scopes(sections, roots, headings) {
                match scope {
                    Scoped::Document => rows.write(ScopeRow {
                        parent: self.view.node_cell(&syntax, id),
                        child: self.view.node_cell(&syntax, id),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, id),
                    }),
                    Scoped::Section(section) => rows.write(ScopeRow {
                        parent: self.view.node_cell(&syntax, section.parent),
                        child: self.view.node_cell(&syntax, id),
                        file: syntax.file,
                        span: ByteSpan {
                            start: self.view.span_at(&syntax, id).start,
                            end: section.end,
                        },
                    }),
                    Scoped::Nothing => {}
                }
            }
        }
    }
}
