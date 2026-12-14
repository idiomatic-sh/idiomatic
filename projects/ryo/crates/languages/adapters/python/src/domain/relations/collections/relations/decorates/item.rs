//! The `decorates` relation of the language: each decorator of a function or a class, in its place, by the dotted name it writes or
//! calls and the arguments it passes; any other decorator has the unknown value of a dynamic decorator.

use crate::domain::extras::types::Extra;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::node::types::Numbered;

use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;

/// Reads the `decorates` rows of one Python file from its syntax tree.
pub(crate) struct DecoratesItem<I>(core::marker::PhantomData<I>);

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem<I> => ryo_language::Decorates, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Decorates as ryo_language::RelationsItem>::Row;
        let names = &mut file.buffers.text;
        for Numbered { id, .. } in NodeService.nodes_of_kind(&file.syntax, Kind::Extra(Extra::Decorator)) {
            let ordinal = NameFactsService.decorator_ordinal(&file.syntax, id);
            if let Some(found) = NameFactsService.decoration(&file.syntax, id, names) {
                rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, id),
                    declaration: NodeService.node_cell(&file.syntax, (file.syntax.table).parent_of(id)),
                    ordinal,
                    target: found
                        .target
                        .map_or(UnresolvedNamesService.unknown(Unresolved::DynamicDecorator), |name| NodeService.word(words, name)),
                    arguments: NodeService.word(words, found.arguments),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
