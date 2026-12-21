//! Classify only the outer node prefix, children before parents.
use super::constants::{ELEMENTS, SHAPE_INDEX};
use super::interface::RustShapesServicePort;
use crate::domain::file_view::types::RustTree;
use crate::domain::model::types::{ReadIndexes, RustShapeClass};
use crate::domain::structural_keys::interface::StructuralKeysServicePort;
use ryo_language::Count;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::keys::types::{InternedKey, KeyBatch};
use ryo_language::author::concepts::shapes::types::ShapeStep;
use ryo_language::{
    CountName, DiagnosticRows, FileSummary, Instruments, MeasurementCount, PointName, Position,
    TreeImpact,
};

/// Classify nodes against their children in reverse preorder.
pub(super) struct RustShapesService<I, K, R> {
    /// Worker recorder.
    instruments: I,
    /// Structural key equality policy.
    keys: K,
    /// Rust grammar rules.
    rules: R,
}
impl<I: Instruments, K: KeysServicePort, R: StructuralKeysServicePort> RustShapesService<I, K, R> {
    /// Select the policies used for one worker.
    pub(super) const fn new(instruments: I, keys: K, rules: R) -> Self {
        Self {
            instruments,
            keys,
            rules,
        }
    }
    /// Write representatives into the reusable outer-node index.
    fn classify(&self, tree: &RustTree<'_>, indexes: &mut ReadIndexes, count: Count) -> KeyBatch {
        let count = usize::from(count);
        let classes = &mut indexes.classes;
        if classes.try_reserve(count).is_err() {
            return KeyBatch::Partial;
        }
        classes.resize(count, RustShapeClass::Unclassified);
        for raw in (0..count).rev() {
            let Ok(id) = u32::try_from(raw) else {
                return KeyBatch::Partial;
            };
            let at = Position::from(id);
            let class = match self.rules.build(
                tree,
                &mut indexes.shape_words,
                at,
                &mut indexes.keys,
                classes,
                &mut indexes.literal,
            ) {
                ShapeStep::Built => match self.keys.intern_key(&mut indexes.keys, at) {
                    InternedKey::Representative(rep) => rep,
                    InternedKey::Refused => return KeyBatch::Partial,
                },
                ShapeStep::SameAs(child) => {
                    let Ok(i) = usize::try_from(u32::from(child)) else {
                        return KeyBatch::Partial;
                    };
                    let Some(RustShapeClass::Representative(rep)) = classes.get(i).copied() else {
                        return KeyBatch::Partial;
                    };
                    rep
                }
                ShapeStep::Skipped => continue,
                ShapeStep::Unbuilt => return KeyBatch::Partial,
            };
            if let Some(slot) = classes.get_mut(raw) {
                *slot = RustShapeClass::Representative(class);
            }
        }
        KeyBatch::Complete
    }
}
impl<I: Instruments, K: KeysServicePort, R: StructuralKeysServicePort> RustShapesServicePort
    for RustShapesService<I, K, R>
{
    fn prepare(&self, tree: &RustTree<'_>, indexes: &mut ReadIndexes) -> KeyBatch {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustShapesService.prepare)
        )));
        if let Some(result) = indexes.prepared {
            return result;
        }
        let result = if DiagnosticRows::from(tree.elements)
            .any(|row| row.metadata.impact != TreeImpact::Preserved)
        {
            KeyBatch::Partial
        } else {
            let start = self.instruments.enter(PointName::from(SHAPE_INDEX));
            let summary = FileSummary::from(tree.elements);
            let result = self.classify(tree, indexes, summary.nodes);
            self.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(ELEMENTS),
                    value: u64::from(u32::from(summary.own_end)).into(),
                }],
            );
            result
        };
        indexes.prepared = Some(result);
        result
    }
    fn class_at(&self, indexes: &ReadIndexes, at: Position) -> RustShapeClass {
        if indexes.prepared != Some(KeyBatch::Complete) {
            return RustShapeClass::Unclassified;
        }
        let Ok(i) = usize::try_from(u32::from(at)) else {
            return RustShapeClass::Unclassified;
        };
        indexes
            .classes
            .get(i)
            .copied()
            .unwrap_or(RustShapeClass::Unclassified)
    }
}
