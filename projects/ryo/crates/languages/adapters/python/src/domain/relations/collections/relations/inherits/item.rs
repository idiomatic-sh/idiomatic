//! The `inherits` relation of the language: each positional base of a class, by the dotted name it writes (`Generic[T]` names
//! `Generic`); a starred base has the unknown value of a star base, any other the unknown value of a dynamic base. A keyword such as
//! `metaclass=` is no base.

use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::NodeLookup as _;
use crate::domain::node::interface::{IndexNodes as _, NodeRows as _, NodeWords as _};
use crate::domain::relations::types::PythonFile;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::node::types::Numbered;

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Expr};

/// Reads the `inherits` rows of one Python file from its syntax tree.
pub(crate) struct InheritsItem<I>(core::marker::PhantomData<I>);

/// The row of the base `expression` of the class at `class`; none for an expression the walk gave no id.
fn base_row(
    file: &mut PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
    >,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    class: ryo_language::Position,
    expression: &Expr,
) -> Option<ryo_language::InheritsRow> {
    let at = file.nodes.id_of(expression)?;
    let name = &mut file.buffers.text;
    let target = match NameFactsService.base(expression, name) {
        Some(reason) => UnresolvedNamesService.unknown(reason),
        None => file
            .nodes
            .word(words, ryo_language::NameText::from(name.0.as_ref())),
    };
    Some(ryo_language::InheritsRow {
        occurrence: file.nodes.node_cell(&file.syntax, at),
        declaration: file.nodes.node_cell(&file.syntax, class),
        target,
        file: file.syntax.file,
        span: file.nodes.span_at(&file.syntax, at),
    })
}

/// The class whose arguments hold the node `at` directly, with those arguments' bases: none for a node that stands anywhere
/// else.
fn bases_above<'f>(
    file: &PythonFile<
        'f,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
    >,
    at: ryo_language::Position,
) -> Option<Numbered<'f>> {
    let arguments = ModelLexicalService.parent_of(file.syntax.tree, at);
    let class = ModelLexicalService.parent_of(file.syntax.tree, arguments);
    let node = file.nodes.node_at(&file.syntax, class)?;
    let held = matches!(
        file.nodes.node_at(&file.syntax, arguments)?,
        AnyNodeRef::Arguments(_)
    );
    (held && matches!(node, AnyNodeRef::StmtClassDef(_))).then_some(Numbered { id: class, node })
}

// The engine fills `inherits` from the walked file: every row of the file, or the row of one base, read from the class above it.
ryo_language::fills! {
    InheritsItem<I> => ryo_language::Inherits, file('f, PythonFile<'f, I>) |file, words, rows| {
        for Numbered { id, node } in file.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::ClassDef)) {
            let AnyNodeRef::StmtClassDef(class) = node else {
                continue;
            };
            let Some(arguments) = &class.arguments else {
                continue;
            };
            for expression in &arguments.args {
                if let Some(row) = base_row(file, words, id, expression) {
                    rows.write(row);
                }
            }
        }
    }
    key(ryo_language::Column::Inherits(ryo_language::InheritsColumn::Occurrence)) |file, words, key, rows| {
        let Some(at) = file.nodes.keyed_node(&file.syntax, key) else {
            return;
        };
        let Some(Numbered { id, node: AnyNodeRef::StmtClassDef(class) }) = bases_above(file, at) else {
            return;
        };
        let bases = class.arguments.iter().flat_map(|arguments| &arguments.args);
        for expression in bases {
            if file.nodes.id_of(expression) != Some(at) { continue; }
            if let Some(row) = base_row(file, words, id, expression) {
                rows.write(row);
            }
        }
    }
}
