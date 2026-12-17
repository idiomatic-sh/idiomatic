//! The `inherits` relation of the language: each positional base of a class, by the dotted name it writes (`Generic[T]` names
//! `Generic`); a starred base has the unknown value of a star base, any other the unknown value of a dynamic base. A keyword such as
//! `metaclass=` is no base.
use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;

use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameSyntaxServicePort;

use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Expr};
use ryo_language::Dictionary;
use ryo_language::Inherits;
use ryo_language::InheritsRow;
use ryo_language::NameText;
use ryo_language::Position;

/// Reads the `inherits` rows of one Python file from its syntax tree.
pub(super) struct InheritsItem<I, H, G, Voc, S> {
    /// Argument and dotted name policy.
    names: H,
    /// Selected scope projection.
    scope: S,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected nodes.
    nodes: G,
}

impl<H: NameSyntaxServicePort, S: ModelLexicalServicePort, Voc: NameBatchServicePort, I, G>
    InheritsItem<I, H, G, Voc, S>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(names: H, scope: S, spelling: Voc, instruments: I, nodes: G) -> Self {
        Self {
            names,
            scope,
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<
    H: NameSyntaxServicePort,
    S: ModelLexicalServicePort,
    Voc: NameBatchServicePort,
    I,
    G: NodeServicePort,
> InheritsItem<I, H, G, Voc, S>
{
    /// The row of the base `expression` of the class at `class`; none for an expression the walk gave no id.
    fn base_row(
        &self,
        file: &SyntaxFile<'_>,
        words: &mut Dictionary,
        name: &mut TextBuffer,
        class: Position,
        expression: &Expr,
    ) -> Option<InheritsRow> {
        let at = self.nodes.id_of(expression)?;
        let target = match self.names.base(expression, name) {
            Some(reason) => self.spelling.unknown(reason),
            None => self.spelling.word(words, NameText::from(name.0.as_ref())),
        };
        Some(InheritsRow {
            occurrence: self.nodes.node_cell(file, at),
            declaration: self.nodes.node_cell(file, class),
            target,
            file: file.file,
            span: self.nodes.span_at(file, at),
        })
    }

    /// The class whose arguments hold the node `at` directly, with those arguments' bases: none for a node that stands anywhere
    /// else.
    fn bases_above<'f>(&self, file: &SyntaxFile<'f>, at: Position) -> Option<Numbered<'f>> {
        let arguments = self.scope.parent_of(file.tree, at);
        let class = self.scope.parent_of(file.tree, arguments);
        let node = self.nodes.node_at(file, class)?;
        let held = matches!(
            self.nodes.node_at(file, arguments)?,
            AnyNodeRef::Arguments(_)
        );
        (held && matches!(node, AnyNodeRef::StmtClassDef(_)))
            .then_some(Numbered { id: class, node })
    }
}

// The engine fills `inherits` from the walked file: every row of the file, or the row of one base, read from the class above it.
ryo_language::fills! {
    InheritsItem<I,H:NameSyntaxServicePort, G: NodeServicePort, Voc: NameBatchServicePort,S:ModelLexicalServicePort> => Inherits, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            let name = &mut file.buffers.text;
            for Numbered { id, node } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::ClassDef)) {
                let AnyNodeRef::StmtClassDef(class) = node else {
                    continue;
                };
                let Some(arguments) = &class.arguments else {
                    continue;
                };
                for expression in &arguments.args {
                    if let Some(row) = owner.base_row(&file.syntax, words, name, id, expression) {
                        rows.write(row);
                    }
                }
            }
        }
        key(ryo_language::Column::Inherits(ryo_language::InheritsColumn::Occurrence)) |file, words, key, rows, owner| {
            let Some(at) = owner.nodes.keyed_node(&file.syntax, key) else {
                return;
            };
            let Some(Numbered { id, node: AnyNodeRef::StmtClassDef(class) }) = owner.bases_above(&file.syntax, at) else {
                return;
            };
            let bases = class.arguments.iter().flat_map(|arguments| &arguments.args);
            for expression in bases.filter(|expression| owner.nodes.id_of(*expression) == Some(at)) {
                if let Some(row) = owner.base_row(&file.syntax, words, &mut file.buffers.text, id, expression) {
                    rows.write(row);
                }
            }
        }
}
