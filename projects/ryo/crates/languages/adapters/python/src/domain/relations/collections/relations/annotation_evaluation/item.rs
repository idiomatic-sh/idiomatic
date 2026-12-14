//! Write when Python evaluates each element of an annotation, from the walked file.

use super::constants::INCOMPLETE;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluation as _;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;

use crate::types::IndexedFile;

use crate::domain::relations::collections::relations::compiler_feature::feature_flag;
use crate::domain::syntax::constants::MODULE_FUTURE_ANNOTATIONS;
use ryo_language::{Position, TreeText as _};

/// Reads when each element of an annotation is evaluated.
pub(super) struct AnnotationEvaluationItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> AnnotationEvaluationItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `annotation-evaluation` from the walked file: every row of the file, once.
impl<I: ryo_language::Instruments> ryo_language::FillItem for AnnotationEvaluationItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::AnnotationEvaluation;

    ryo_language::fills! {
        method AnnotationEvaluationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows_out: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Out = <ryo_language::AnnotationEvaluation as ryo_language::RelationsItem>::Row;
            if file.syntax.completeness.syntax != ryo_language::SyntaxCompleteness::Complete {
                rows_out.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
            } else if file.evaluations.has_annotation(file.syntax.table) == ryo_language::Flag::Raised {
                let future = feature_flag(file.syntax.table.property_of(Position::from(0), MODULE_FUTURE_ANNOTATIONS));
                let target = file.evaluations.target(future, file.target);
                let memo = &mut file.model.words.get_mut().fixed;
                let number = file.syntax.file;
                file.evaluations.rows(
                    file.syntax.table,
                    target,
                    file.syntax.tree.segments.iter().map(|segment| segment.root),
                    &mut file.buffers.annotations,
                    &mut |answer| {
                    rows_out.write(Out {
                        id: ryo_language::Cells::node_id(&ryo_language::CellsService, number, answer.id),
                        root: ryo_language::Cells::node_id(&ryo_language::CellsService, number, answer.root),
                        evaluation: ModelNamesService.fixed_word(words, memo, answer.evaluation),
                        mode: ModelNamesService.fixed_word(words, memo, answer.mode),
                        file: number,
                    });
                });
            } else {
                // No annotations present in this file.
            }
        }
    }
}
