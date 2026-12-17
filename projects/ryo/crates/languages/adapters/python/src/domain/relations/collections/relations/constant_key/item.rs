//! Read supported constant-expression equivalence classes.
use crate::domain::key_facts::constants::{INCOMPLETE, STORAGE_REFUSED};
use crate::domain::key_facts::interface::KeyFactsServicePort;
use crate::domain::key_facts::types::KeyBuild;
use crate::domain::model::types::{KeyClass, KeyTableState};

use crate::domain::model_view::types::PartState;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;

use crate::domain::model_view::types::PythonFile;
use ryo_language::ConstantKey;
use ryo_language::ConstantKeyRow;
use ryo_language::Dictionary;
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

impl<I, G: NodeServicePort, K: KeyFactsServicePort> ConstantKeyItem<I, G, K> {
    /// The row of the constant `id`, whose value's class is `class`.
    fn key_row(&self, file: &SyntaxFile<'_>, id: Position, class: KeyClass) -> ConstantKeyRow {
        let (id, key) = (
            self.nodes.table_id(file.tree.segments, id),
            self.nodes
                .table_id(file.tree.segments, class.representative),
        );
        ConstantKeyRow {
            id: self.nodes.node_cell(file, id),
            key: self.nodes.node_cell(file, key),
            file: file.file,
            span: self.nodes.span_at(file, id),
        }
    }

    /// Keys the constants of the file, when no fill of the file has yet: a value's class is named by a member of it, so the
    /// constants are keyed whole, once, by the first fill that asks, whole or by key.
    fn keyed_constants(&self, file: &mut PythonFile<'_>, words: &mut Dictionary) -> KeyTableState {
        if file.analysed.keys == PartState::Pending {
            let index = &mut file.buffers.keys;
            let state = self.keys.keyed(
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
        }
    }
}

// The engine fills `constant-key` from the walked file: every row of the file, or the row of one constant, read from the class
// the file's keys give it.
ryo_language::fills! {
    ConstantKeyItem<I, G: NodeServicePort, K: KeyFactsServicePort> => ConstantKey, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            if owner.keyed_constants(file, words) == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            let classes = file.buffers.keys.classes.iter();
            for (place, class) in classes.enumerate() {
                if let Some(class) = class {
                    let place = Position::from(u32::try_from(place).unwrap_or(u32::MAX));
                    rows.write(owner.key_row(&file.syntax, place, *class));
                }
            }
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
        }
        key(ryo_language::Column::ConstantKey(ryo_language::ConstantKeyColumn::Id)) |file, words, key, rows, owner| {
            if owner.keyed_constants(file, words) == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            let found = owner.nodes.keyed_place(file.syntax.file, file.syntax.tree, key)
                .and_then(|place| Some((place, file.buffers.keys.classes.get(usize::from(owner.nodes.index_of(place))).copied().flatten()?)));
            if let Some((place, class)) = found {
                rows.write(owner.key_row(&file.syntax, place, class));
            }
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
        }
}
