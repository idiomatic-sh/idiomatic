//! Read Rust scopes and stream their rows in syntax order.

use super::interface::ReadScopes as _;
use super::types::Namelessness;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::Kind;
use ryo_language::{Dictionary, FunctionRow, Rows, ScopeRow, Tree};

use super::constants::FILE_OWNER;

/// Read scopes with the worker selected at the provider root.
#[derive(Clone, Debug)]
pub(crate) struct ScopesService<V, I> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
}
impl<V: ReadFile, I: ryo_language::Instruments> ScopesService<V, I> {
    /// Bind grammar and instrumentation once for this worker.
    #[must_use = "retain the selected reader"]
    pub(crate) const fn new(reader: V, instruments: I) -> Self {
        Self {
            reader,
            instruments,
        }
    }
}
impl<V: ReadFile, I: ryo_language::Instruments> super::interface::ReadScopes
    for ScopesService<V, I>
{
    fn enclosing_function(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        let syntax = self.reader.syntax();
        syntax
            .ancestors(tree, at)
            .find(|each| syntax.kind(tree, *each) == Kind::Node(Node::Fn))
    }

    fn enclosing_scope(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> ryo_language::Position {
        let syntax = self.reader.syntax();
        syntax
            .ancestors(tree, at)
            .find(|each| {
                matches!(
                    syntax.kind(tree, *each),
                    Kind::Node(Node::Fn | Node::Impl | Node::Trait | Node::Module)
                )
            })
            .unwrap_or(FILE_OWNER)
    }

    fn owner(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        let syntax = self.reader.syntax();
        syntax.node_id(
            tree,
            self.enclosing_function(tree, at).unwrap_or(FILE_OWNER),
        )
    }

    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
        let syntax = self.reader.syntax();
        if syntax.kind(tree, at) == Kind::Node(Node::Fn)
            && syntax.child(tree, at, Kind::Node(Node::Name)).is_none()
        {
            Namelessness::Nameless
        } else {
            Namelessness::Named
        }
    }
}
impl<V: ReadFile, I: ryo_language::Instruments> super::interface::Scopes for ScopesService<V, I> {
    fn scope_rows(&self, file: FileParts<'_>, rows: &mut impl Rows<ScopeRow>) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.scope_rows)
            )));
        let FileParts { tree, .. } = file;
        let wanted = [
            syntax.kind_bits(Kind::Node(Node::SourceFile)),
            syntax.kind_bits(Kind::Node(Node::Module)),
            syntax.kind_bits(Kind::Node(Node::Impl)),
            syntax.kind_bits(Kind::Node(Node::Trait)),
            syntax.kind_bits(Kind::Node(Node::Fn)),
        ];
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            if self.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let enclosing = self.enclosing_scope(&tree, at);
            rows.write(ScopeRow {
                parent: syntax.node_id(&tree, enclosing),
                child: syntax.node_id(&tree, at),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
    fn function_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<FunctionRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.function_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let fn_kind = syntax.kind_bits(Kind::Node(Node::Fn));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != fn_kind {
                continue;
            }
            let Some(node) = syntax.child(&tree, at, Kind::Node(Node::Name)) else {
                continue;
            };
            let ryo_language::FirstToken::Text(name) = syntax.first_token_text(&tree, node) else {
                continue;
            };
            rows.write(FunctionRow {
                id: syntax.node_id(&tree, at),
                name: self.reader.cell(name, symbols, tree.source, words),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
