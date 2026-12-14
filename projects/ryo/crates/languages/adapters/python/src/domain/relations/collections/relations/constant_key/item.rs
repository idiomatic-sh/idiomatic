//! Read supported constant-expression equivalence classes.

use crate::domain::key_facts::constants::STORAGE_REFUSED;
use crate::domain::key_facts::interface::KeyFactsServicePort;
use crate::domain::model::types::KeyClass;
use crate::domain::model::types::KeyTableState;
use crate::domain::relations::types::PythonFile;
use crate::types::IndexedFile;

use crate::domain::key_facts::types::KeyBuild;
use crate::domain::model_view::types::PartState;

use crate::domain::key_facts::constants::INCOMPLETE;
use crate::domain::node::types::SyntaxFile;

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

/// Says the relation is read only in part when the parser did not read the whole file: a constant may be missing.
fn told_incomplete(
    file: &PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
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

impl<I, G: crate::domain::node::interface::NodeServicePort, K: KeyFactsServicePort>
    ConstantKeyItem<I, G, K>
{
    /// The row of the constant `id`, whose value's class is `class`.
    fn key_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: ryo_language::Position,
        class: KeyClass,
    ) -> ryo_language::ConstantKeyRow {
        let (id, key) = (
            self.nodes.table_id(file.tree.segments, id),
            self.nodes
                .table_id(file.tree.segments, class.representative),
        );
        ryo_language::ConstantKeyRow {
            id: self.nodes.node_cell(file, id),
            key: self.nodes.node_cell(file, key),
            file: file.file,
            span: self.nodes.span_at(file, id),
        }
    }

    /// Keys the constants of the file, when no fill of the file has yet: a value's class is named by a member of it, so the
    /// constants are keyed whole, once, by the first fill that asks, whole or by key.
    fn keyed_constants(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl crate::domain::node::interface::NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    ) -> KeyTableState {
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
impl<
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    K: KeyFactsServicePort,
> ryo_language::FillItem for ConstantKeyItem<I, G, K>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::ConstantKey;

    ryo_language::fills! {
        method ConstantKeyItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            if self.keyed_constants(file, words) == KeyTableState::Partial {
                rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
                return;
            }
            let classes = file.buffers.keys.classes.iter();
            for (place, class) in classes.enumerate() {
                if let Some(class) = class {
                    let place = ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX));
                    rows.write(self.key_row(&file.syntax, place, *class));
                }
            }
            told_incomplete(file, rows);
        }
    }
}

impl<
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    K: KeyFactsServicePort,
> ryo_language::KeyedFillItem for ConstantKeyItem<I, G, K>
{
    ryo_language::fills! {
        method ConstantKeyItem, self, kit = &self.instruments;
        keys(ryo_language::ConstantKey);
        key(ryo_language::Column::ConstantKey(ryo_language::ConstantKeyColumn::Id)) |file, words, key, rows| {
            if self.keyed_constants(file, words) == KeyTableState::Partial {
                rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
                return;
            }
            let found = self.nodes.keyed_place(file.syntax.file, file.syntax.tree, key)
                .and_then(|place| Some((place, file.buffers.keys.classes.get(usize::from(self.nodes.index_of(place))).copied().flatten()?)));
            if let Some((place, class)) = found {
                rows.write(self.key_row(&file.syntax, place, class));
            }
            told_incomplete(file, rows);
        }
    }
}
