//! The `static_call` relation of the language: every call, by the dotted name it calls; a callee that is no dotted name has the
//! unknown value of a dynamic callee.

use crate::domain::keyed_rows::interface::PrepareLexical;

use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::node_categories::interface::NodeCategories as _;
use crate::domain::node_projection::interface::NodeLookup as _;
use crate::domain::node_projection::interface::{NodeRows as _, NodeWords as _};
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::nodes::types::Node;

use crate::domain::relations::types::PythonFile;
use crate::domain::syntax::types::Kind;

use crate::domain::unresolved_names::types::Dottedness;

use crate::domain::node_projection::types::Numbered;
use ruff_python_ast::AnyNodeRef;

/// Reads the `static-call` rows of one Python file from its syntax tree.
pub(crate) struct StaticCallItem<I>(core::marker::PhantomData<I>);

// The engine fills `static-call` from the walked file: every call, by the dotted name it calls.
ryo_language::fills! {
    StaticCallItem<I> => ryo_language::StaticCall, file('f, PythonFile<'f, I>) readers(readers: PrepareLexical) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::StaticCall as ryo_language::RelationsItem>::Row;
        let children = file.children;
        readers.prepare_lexical((&mut *file).into());
        let scope_of = &file.model.lexical.scope_of;
        let names = &mut file.buffers.text;
        for Numbered { id, node } in file.nodes.nodes_of_kind(&file.syntax, Kind::Node(Node::Call)) {
            let Some(callee) = children.expressions_of(&file.syntax, id).next() else {
                continue;
            };
            let AnyNodeRef::ExprCall(call) = node else {
                continue;
            };
            names.0.clear();
            let target = if file.name_facts.dotted(&call.func, names) == Dottedness::Dotted {
                file.nodes.word(words, ryo_language::NameText::from(names.0.as_ref()))
            } else {
                file.unresolved.unknown(Unresolved::DynamicCallee)
            };
            rows.write(Row {
                occurrence: file.nodes.node_cell(&file.syntax, id),
                owner: file.nodes.node_cell(&file.syntax, file.nodes.scope_id(&file.syntax, scope_of, id)),
                target,
                file: file.syntax.file,
                span: file.nodes.span_at(&file.syntax, callee),
            });
        }
    }
}
