//! The `inherits` relation of the language: each positional base of a class, by the dotted name it writes (`Generic[T]` names
//! `Generic`); a starred base has the unknown value of a star base, any other the unknown value of a dynamic base. A keyword such as
//! `metaclass=` is no base.

use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::types::IndexedFile;

use crate::domain::node::types::{Numbered, SyntaxFile};

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Expr};

/// Reads the `inherits` rows of one Python file from its syntax tree.
pub(super) struct InheritsItem<I, G, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected nodes.
    nodes: G,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G>
    InheritsItem<I, G, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I,
    G: crate::domain::node::interface::NodeServicePort,
> InheritsItem<I, G, Voc>
{
    /// The row of the base `expression` of the class at `class`; none for an expression the walk gave no id.
    fn base_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        name: &mut TextBuffer,
        class: ryo_language::Position,
        expression: &Expr,
    ) -> Option<ryo_language::InheritsRow> {
        let at = self.nodes.id_of(expression)?;
        let target = match NameFactsService.base(expression, name) {
            Some(reason) => UnresolvedNamesService.unknown(reason),
            None => self
                .spelling
                .word(words, ryo_language::NameText::from(name.0.as_ref())),
        };
        Some(ryo_language::InheritsRow {
            occurrence: self.nodes.node_cell(file, at),
            declaration: self.nodes.node_cell(file, class),
            target,
            file: file.file,
            span: self.nodes.span_at(file, at),
        })
    }

    /// The class whose arguments hold the node `at` directly, with those arguments' bases: none for a node that stands anywhere
    /// else.
    fn bases_above<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        at: ryo_language::Position,
    ) -> Option<Numbered<'f>> {
        let arguments = ModelLexicalService.parent_of(file.tree, at);
        let class = ModelLexicalService.parent_of(file.tree, arguments);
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
impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
> ryo_language::FillItem for InheritsItem<I, G, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Inherits;

    ryo_language::fills! {
        method InheritsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            let name = &mut file.buffers.text;
            for Numbered { id, node } in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::ClassDef)) {
                let AnyNodeRef::StmtClassDef(class) = node else {
                    continue;
                };
                let Some(arguments) = &class.arguments else {
                    continue;
                };
                for expression in &arguments.args {
                    if let Some(row) = self.base_row(&file.syntax, words, name, id, expression) {
                        rows.write(row);
                    }
                }
            }
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
> ryo_language::KeyedFillItem for InheritsItem<I, G, Voc>
{
    ryo_language::fills! {
        method InheritsItem, self, kit = &self.instruments;
        keys(ryo_language::Inherits);
        key(ryo_language::Column::Inherits(ryo_language::InheritsColumn::Occurrence)) |file, words, key, rows| {
            let Some(at) = self.nodes.keyed_node(&file.syntax, key) else {
                return;
            };
            let Some(Numbered { id, node: AnyNodeRef::StmtClassDef(class) }) = self.bases_above(&file.syntax, at) else {
                return;
            };
            let bases = class.arguments.iter().flat_map(|arguments| &arguments.args);
            for expression in bases.filter(|expression| self.nodes.id_of(*expression) == Some(at)) {
                if let Some(row) = self.base_row(&file.syntax, words, &mut file.buffers.text, id, expression) {
                    rows.write(row);
                }
            }
        }
    }
}
