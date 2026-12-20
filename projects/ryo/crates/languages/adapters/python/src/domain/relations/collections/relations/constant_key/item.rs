//! Read supported constant-expression equivalence classes.
use crate::domain::key_facts::constants::{INCOMPLETE, STORAGE_REFUSED};
use crate::domain::key_facts::interface::KeyFactsServicePort;
use crate::domain::key_facts::types::KeyBuild;
use crate::domain::model::types::KeyTableState;
use ryo_language::TableOrdinal;

use crate::domain::model_view::types::PartState;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::model_view::types::PythonFile;
use ryo_language::Column;
use ryo_language::ConstantKey;
use ryo_language::ConstantKeyColumn;
use ryo_language::ConstantKeyRow;
use ryo_language::Missing;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::author::types::SyntaxCompleteness;

/// Reads one source's supported constant-expression keys.
pub(super) struct ConstantKeyItem<I, G, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected nodes.
    nodes: G,
    /// Whole-file key analysis bound to this reader.
    keys: K,
}

impl<I, G, K> ConstantKeyItem<I, G, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, nodes: G, keys: K) -> Self {
        Self {
            instruments,
            nodes,
            keys,
        }
    }
}

// The engine fills `constant-key` from the walked file: every row of the file, or the row of one constant, read from the class
// the file's keys give it.
ryo_language::fills! {
    ConstantKeyItem<I, G: NodeServicePort, K: KeyFactsServicePort> => ConstantKey, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            let state = if file.analysed.keys == PartState::Pending {
                let index = &mut file.buffers.keys;
                let state = owner.keys.keyed(
                    &file.syntax,
                    &mut KeyBuild {
                        index,
                        words,
                        text: &mut file.buffers.text,
                    },
                );
                file.analysed.keys = PartState::Ready;
                state
            } else {
                file.buffers.keys.state
            };
            if state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            let classes = file.buffers.keys.classes.iter();
            for (place, class) in classes.enumerate() {
                if let Some(class) = class {
                    let place = Position::from(TableOrdinal::from_index(place).0);
                    let (id, key) = (
                        owner.nodes.table_id(file.syntax.tree.segments, place),
                        owner.nodes.table_id(file.syntax.tree.segments, class.representative),
                    );
                    rows.write(ConstantKeyRow {
                        id: owner.nodes.node_cell(&file.syntax, id),
                        key: owner.nodes.node_cell(&file.syntax, key),
                        file: file.syntax.file,
                        span: owner.nodes.span_at(&file.syntax, id),
                    });
                }
            }
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
        }
        key(Column::ConstantKey(ConstantKeyColumn::Id)) |file, words, key, rows, owner| {
            let state = if file.analysed.keys == PartState::Pending {
                let index = &mut file.buffers.keys;
                let state = owner.keys.keyed(
                    &file.syntax,
                    &mut KeyBuild {
                        index,
                        words,
                        text: &mut file.buffers.text,
                    },
                );
                file.analysed.keys = PartState::Ready;
                state
            } else {
                file.buffers.keys.state
            };
            if state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            let found = Option::from(owner.nodes.keyed_place(file.syntax.file, file.syntax.tree, key))
                .and_then(|place| Some((place, file.buffers.keys.classes.get(usize::from(owner.nodes.index_of(place))).copied().flatten()?)));
            if let Some((place, class)) = found {
                let (id, key) = (
                    owner.nodes.table_id(file.syntax.tree.segments, place),
                    owner.nodes.table_id(file.syntax.tree.segments, class.representative),
                );
                rows.write(ConstantKeyRow {
                    id: owner.nodes.node_cell(&file.syntax, id),
                    key: owner.nodes.node_cell(&file.syntax, key),
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, id),
                });
            }
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
        }
}
