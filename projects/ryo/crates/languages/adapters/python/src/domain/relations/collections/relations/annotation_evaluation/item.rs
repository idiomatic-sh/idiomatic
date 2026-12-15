//! Write when Python evaluates each element of an annotation, from the walked file.

use super::constants::INCOMPLETE;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluationServicePort;

use crate::types::IndexedFile;

use crate::domain::relations::collections::relations::compiler_feature::feature_flag;
use crate::domain::syntax::constants::MODULE_FUTURE_ANNOTATIONS;
use ryo_language::Position;

/// Reads when each element of an annotation is evaluated.
pub(super) struct AnnotationEvaluationItem<I, E, Voc, Q> {
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Evaluation policy and traversal bound to this reader.
    evaluations: E,
}

impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I,
    E,
> AnnotationEvaluationItem<I, E, Voc, Q>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(lookup: Q, spelling: Voc, instruments: I, evaluations: E) -> Self {
        Self {
            lookup,
            spelling,
            instruments,
            evaluations,
        }
    }
}

// The engine fills `annotation-evaluation` from the walked file: every row of the file, once.
impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    E: AnnotationEvaluationServicePort,
> ryo_language::FillItem for AnnotationEvaluationItem<I, E, Voc, Q>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::AnnotationEvaluation;

    ryo_language::fills! {
        method AnnotationEvaluationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows_out: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Out = <ryo_language::AnnotationEvaluation as ryo_language::RelationsItem>::Row;
            if file.syntax.completeness.syntax != ryo_language::SyntaxCompleteness::Complete {
                rows_out.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
            } else if self.evaluations.has_annotation(file.syntax.table) == ryo_language::Flag::Raised {
                let future = feature_flag(self.lookup.property_of(file.syntax.table,Position::from(0), MODULE_FUTURE_ANNOTATIONS));
                let target = self.evaluations.target(future, file.target);
                let memo = &mut file.model.words.get_mut().fixed;
                let number = file.syntax.file;
                for answer in self.evaluations.rows(
                    file.syntax.table,
                    target,
                    file.syntax.tree.segments.iter().map(|segment| segment.root),
                    &mut file.buffers.annotations,
                ) {
                    rows_out.write(Out {
                        id: ryo_language::Cells::node_id(&ryo_language::CellsService, number, answer.id),
                        root: ryo_language::Cells::node_id(&ryo_language::CellsService, number, answer.root),
                        evaluation: self.spelling.fixed_word(words, memo, answer.evaluation),
                        mode: self.spelling.fixed_word(words, memo, answer.mode),
                        file: number,
                    });
                }
            } else {
                // No annotations present in this file.
            }
        }
    }
}
