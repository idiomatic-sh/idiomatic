//! The `inherits` relation of the language: each positional base of a class, by the dotted name it writes (`Generic[T]` names
//! `Generic`); a starred base has the unknown value of a star base, any other the unknown value of a dynamic base. A keyword such as
//! `metaclass=` is no base.
use crate::domain::model_lexical::interface::ModelLexicalServicePort;

use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameSyntaxServicePort;

use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Inherits;
use ryo_language::InheritsRow;
use ryo_language::NameText;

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

impl<I, H, G, Voc, S> InheritsItem<I, H, G, Voc, S> {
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
                    let crate::domain::node::types::NodePosition::Present(at) =
                        owner.nodes.id_of(expression)
                    else {
                        continue;
                    };
                    let target = match owner.names.base(expression, name) {
                        crate::domain::name_facts::types::ClassBaseOutcome::Unresolved(reason) => {
                            owner.spelling.unknown(reason)
                        }
                        crate::domain::name_facts::types::ClassBaseOutcome::Resolved => {
                            owner.spelling.word(words, NameText::from(name.0.as_ref()))
                        }
                    };
                    rows.write(InheritsRow {
                        occurrence: owner.nodes.node_cell(&file.syntax, at),
                        declaration: owner.nodes.node_cell(&file.syntax, id),
                        target,
                        file: file.syntax.file,
                        span: owner.nodes.span_at(&file.syntax, at),
                    });
                }
            }
        }
        key(ryo_language::Column::Inherits(ryo_language::InheritsColumn::Occurrence)) |file, words, key, rows, owner| {
            let crate::domain::node::types::NodePosition::Present(at) =
                owner.nodes.keyed_node(&file.syntax, key)
            else {
                return;
            };
            let arguments = owner.scope.parent_of(file.syntax.tree, at);
            let class_id = owner.scope.parent_of(file.syntax.tree, arguments);
            let crate::domain::node::types::FoundNode::Present(AnyNodeRef::StmtClassDef(class)) =
                owner.nodes.node_at(&file.syntax, class_id)
            else {
                return;
            };
            if !matches!(
                owner.nodes.node_at(&file.syntax, arguments),
                crate::domain::node::types::FoundNode::Present(AnyNodeRef::Arguments(_))
            ) {
                return;
            }
            let name = &mut file.buffers.text;
            let bases = class.arguments.iter().flat_map(|args| &args.args);
            for expression in bases.filter(|expression| {
                owner.nodes.id_of(*expression) == crate::domain::node::types::NodePosition::Present(at)
            }) {
                let crate::domain::node::types::NodePosition::Present(base_at) =
                    owner.nodes.id_of(expression)
                else {
                    continue;
                };
                let target = match owner.names.base(expression, name) {
                    crate::domain::name_facts::types::ClassBaseOutcome::Unresolved(reason) => {
                        owner.spelling.unknown(reason)
                    }
                    crate::domain::name_facts::types::ClassBaseOutcome::Resolved => {
                        owner.spelling.word(words, NameText::from(name.0.as_ref()))
                    }
                };
                rows.write(InheritsRow {
                    occurrence: owner.nodes.node_cell(&file.syntax, base_at),
                    declaration: owner.nodes.node_cell(&file.syntax, class_id),
                    target,
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, base_at),
                });
            }
        }
}
