//! The `inherits` relation of the language: each positional base of a class, by the dotted name it writes (`Generic[T]` names
//! `Generic`); a starred base has the unknown value of a star base, any other the unknown value of a dynamic base. A keyword such as
//! `metaclass=` is no base.

use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::types::IndexedFile;

use crate::domain::node::types::{Numbered, SyntaxFile};

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Expr};

/// Reads the `inherits` rows of one Python file from its syntax tree.
pub(super) struct InheritsItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> InheritsItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// The row of the base `expression` of the class at `class`; none for an expression the walk gave no id.
fn base_row(
    file: &SyntaxFile<'_, impl ryo_language::Instruments>,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    name: &mut TextBuffer,
    class: ryo_language::Position,
    expression: &Expr,
) -> Option<ryo_language::InheritsRow> {
    let at = NodeService.id_of(expression)?;
    let target = match NameFactsService.base(expression, name) {
        Some(reason) => UnresolvedNamesService.unknown(reason),
        None => NodeService.word(words, ryo_language::NameText::from(name.0.as_ref())),
    };
    Some(ryo_language::InheritsRow {
        occurrence: NodeService.node_cell(file, at),
        declaration: NodeService.node_cell(file, class),
        target,
        file: file.file,
        span: NodeService.span_at(file, at),
    })
}

/// The class whose arguments hold the node `at` directly, with those arguments' bases: none for a node that stands anywhere
/// else.
fn bases_above<'f>(
    file: &SyntaxFile<'f, impl ryo_language::Instruments>,
    at: ryo_language::Position,
) -> Option<Numbered<'f>> {
    let arguments = ModelLexicalService.parent_of(file.tree, at);
    let class = ModelLexicalService.parent_of(file.tree, arguments);
    let node = NodeService.node_at(file, class)?;
    let held = matches!(
        NodeService.node_at(file, arguments)?,
        AnyNodeRef::Arguments(_)
    );
    (held && matches!(node, AnyNodeRef::StmtClassDef(_))).then_some(Numbered { id: class, node })
}

// The engine fills `inherits` from the walked file: every row of the file, or the row of one base, read from the class above it.
impl<I: ryo_language::Instruments> ryo_language::FillItem for InheritsItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Inherits;

    ryo_language::fills! {
        method InheritsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            let name = &mut file.buffers.text;
            for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(Node::ClassDef)) {
                let AnyNodeRef::StmtClassDef(class) = node else {
                    continue;
                };
                let Some(arguments) = &class.arguments else {
                    continue;
                };
                for expression in &arguments.args {
                    if let Some(row) = base_row(&file.syntax, words, name, id, expression) {
                        rows.write(row);
                    }
                }
            }
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for InheritsItem<I> {
    ryo_language::fills! {
        method InheritsItem, self, kit = &self.instruments;
        keys(ryo_language::Inherits);
        key(ryo_language::Column::Inherits(ryo_language::InheritsColumn::Occurrence)) |file, words, key, rows| {
            let Some(at) = NodeService.keyed_node(&file.syntax, key) else {
                return;
            };
            let Some(Numbered { id, node: AnyNodeRef::StmtClassDef(class) }) = bases_above(&file.syntax, at) else {
                return;
            };
            let bases = class.arguments.iter().flat_map(|arguments| &arguments.args);
            for expression in bases.filter(|expression| NodeService.id_of(*expression) == Some(at)) {
                if let Some(row) = base_row(&file.syntax, words, &mut file.buffers.text, id, expression) {
                    rows.write(row);
                }
            }
        }
    }
}
