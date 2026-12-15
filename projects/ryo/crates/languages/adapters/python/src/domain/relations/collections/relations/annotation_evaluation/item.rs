//! Write when Python evaluates each element of an annotation, from the walked file.

use super::constants::INCOMPLETE;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluationServicePort;

use crate::types::IndexedFile;

use crate::domain::relations::collections::relations::compiler_feature::feature_flag;
use crate::domain::syntax::constants::MODULE_FUTURE_ANNOTATIONS;
use ryo_language::{Position, TreeText as _};

/// Reads when each element of an annotation is evaluated.
pub(super) struct AnnotationEvaluationItem<I, E, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Evaluation policy and traversal bound to this reader.
    evaluations: E,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, E>
    AnnotationEvaluationItem<I, E, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, evaluations: E) -> Self {
        Self {
            spelling,
            instruments,
            evaluations,
        }
    }
}

// The engine fills `annotation-evaluation` from the walked file: every row of the file, once.
impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    E: AnnotationEvaluationServicePort,
> ryo_language::FillItem for AnnotationEvaluationItem<I, E, Voc>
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
                let future = feature_flag(file.syntax.table.property_of(Position::from(0), MODULE_FUTURE_ANNOTATIONS));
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
