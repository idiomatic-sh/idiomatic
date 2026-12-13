//! Read supported constant-expression equivalence classes.

use crate::domain::key_facts::constants::STORAGE_REFUSED;
use crate::domain::key_facts::interface::KeyFacts as _;
use crate::domain::model::types::KeyClass;
use crate::domain::model::types::KeyTableState;
use crate::domain::node::interface::NodeIdentity as _;
use crate::domain::node::interface::{NodePositions as _, NodeRows as _};
use crate::domain::relations::types::PythonFile;

use crate::domain::key_facts::types::KeyBuild;
use crate::domain::model_view::types::PartState;

use crate::domain::key_facts::constants::INCOMPLETE;

/// Reads one source's supported constant-expression keys.
pub(crate) struct ConstantKeyItem<I>(core::marker::PhantomData<I>);

/// Says the relation is read only in part when the parser did not read the whole file: a constant may be missing.
fn told_incomplete(
    file: &PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
    >,
    rows: &mut impl ryo_language::Rows<ryo_language::ConstantKeyRow>,
) {
    if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        rows.partial(
            ryo_language::ReportText::from(INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
}

/// The row of the constant `id`, whose value's class is `class`.
fn key_row(
    file: &PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
    >,
    id: ryo_language::Position,
    class: KeyClass,
) -> ryo_language::ConstantKeyRow {
    let (id, key) = (
        file.nodes.table_id(file.syntax.tree.segments, id),
        file.nodes
            .table_id(file.syntax.tree.segments, class.representative),
    );
    ryo_language::ConstantKeyRow {
        id: file.nodes.node_cell(&file.syntax, id),
        key: file.nodes.node_cell(&file.syntax, key),
        file: file.syntax.file,
        span: file.nodes.span_at(&file.syntax, id),
    }
}

/// Keys the constants of the file, when no fill of the file has yet: a value's class is named by a member of it, so the
/// constants are keyed whole, once, by the first fill that asks, whole or by key.
pub(crate) fn keyed_constants(
    file: &mut PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
    >,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
) {
    if file.analysed.keys == PartState::Pending {
        let index = &mut file.buffers.keys;
        file.keys.keyed(
            &file.syntax,
            &mut KeyBuild {
                index,
                words,
                text: &mut file.buffers.text,
            },
        );
        file.analysed.keys = PartState::Ready;
    }
}

// The engine fills `constant-key` from the walked file: every row of the file, or the row of one constant, read from the class
// the file's keys give it.
ryo_language::fills! {
    ConstantKeyItem<I> => ryo_language::ConstantKey, file('f, PythonFile<'f, I>) |file, words, rows| {
        keyed_constants(file, words);
        if file.buffers.keys.state == KeyTableState::Partial {
            rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
            return;
        }
        let classes = file.buffers.keys.classes.iter();
        for (place, class) in classes.enumerate() {
            if let Some(class) = class {
                let place = ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX));
                rows.write(key_row(file, place, *class));
            }
        }
        told_incomplete(file, rows);
    }
    key(ryo_language::Column::ConstantKey(ryo_language::ConstantKeyColumn::Id)) |file, words, key, rows| {
        keyed_constants(file, words);
        if file.buffers.keys.state == KeyTableState::Partial {
            rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
            return;
        }
        let found = file.nodes.keyed_place(file.syntax.file, file.syntax.tree, key)
            .and_then(|place| Some((place, file.buffers.keys.classes.get(usize::from(file.nodes.index_of(place))).copied().flatten()?)));
        if let Some((place, class)) = found {
            rows.write(key_row(file, place, class));
        }
        told_incomplete(file, rows);
    }
}
