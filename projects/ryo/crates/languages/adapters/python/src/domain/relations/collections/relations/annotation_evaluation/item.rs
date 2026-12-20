//! Write when Python evaluates each element of an annotation, from the walked file.
use super::constants::INCOMPLETE;
use crate::domain::annotation_evaluation::interface::{
    AnnotationEvaluationServicePort, AnnotationTraversalServicePort as _,
};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::syntax::constants::MODULE_FUTURE_ANNOTATIONS;
use crate::domain::syntax::types::RecordedAnnotations;
use ryo_language::AnnotationEvaluation;
use ryo_language::Position;
use ryo_language::TreeLookupServicePort as TreeLookup;

/// Reads when each element of an annotation is evaluated.
pub(super) struct AnnotationEvaluationItem<I, E, Voc, Q, G> {
    /// Encode nodes through the selected syntax reader.
    nodes: G,
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Evaluation policy and traversal bound to this reader.
    evaluations: E,
}

impl<I, E, Voc, Q, G> AnnotationEvaluationItem<I, E, Voc, Q, G> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        nodes: G,
        lookup: Q,
        spelling: Voc,
        instruments: I,
        evaluations: E,
    ) -> Self {
        Self {
            nodes,
            lookup,
            spelling,
            instruments,
            evaluations,
        }
    }
}

// The engine fills `annotation-evaluation` from the walked file: every row of the file, once.
ryo_language::fills! {
    AnnotationEvaluationItem<I, E: AnnotationEvaluationServicePort, Voc: NameBatchServicePort, Q: TreeLookup,G:NodeServicePort> => AnnotationEvaluation, file<'f>(PythonFile<'f>) |file, words, rows_out, _kit, owner| {
            /// One row of the relation.
            type Out = <AnnotationEvaluation as ryo_language::RelationsItem>::Row;
            if file.syntax.completeness.syntax != ryo_language::author::types::SyntaxCompleteness::Complete {
                rows_out.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
            } else if owner.evaluations.has_annotation(file.syntax.table) == ryo_language::Flag::Raised {
                let future = RecordedAnnotations::from(owner.lookup.property_of(file.syntax.table,Position::from(0), MODULE_FUTURE_ANNOTATIONS)).0;
                let target = owner.evaluations.target(
                    crate::domain::annotation_evaluation::types::FutureAnnotationsFlag::from(future),
                    file.target,
                );
                let memo = &mut file.model.words.get_mut().fixed;
                let number = file.syntax.file;
                for answer in E::Traversal::from((&owner.evaluations,&mut file.buffers.annotations)).rows(
                    file.syntax.table,
                    target,
                    file.syntax.tree.segments.iter().map(|segment| segment.root),

                ) {
                    rows_out.write(Out {
                        id: owner.nodes.node_cell(&file.syntax, answer.id),
                        root: owner.nodes.node_cell(&file.syntax, answer.root),
                        evaluation: owner.spelling.fixed_word(words, memo, answer.evaluation),
                        mode: owner.spelling.fixed_word(words, memo, answer.mode),
                        file: number,
                    });
                }
            } else {
                // No annotations present in this file.
            }
        }
}
