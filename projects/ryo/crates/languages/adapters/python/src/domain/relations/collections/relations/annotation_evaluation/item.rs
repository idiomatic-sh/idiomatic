//! Write when Python evaluates each element of an annotation, from the walked file.

use super::constants::INCOMPLETE;
use crate::domain::annotation_evaluation::interface::AnnotationEvaluation as _;
use crate::domain::model_names::interface::ModelNames as _;

use crate::domain::relations::types::PythonFile;

use crate::domain::node_projection::interface::NodeRows as _;

/// Reads when each element of an annotation is evaluated.
pub(crate) struct AnnotationEvaluationItem<I>(core::marker::PhantomData<I>);

// The engine fills `annotation-evaluation` from the walked file: every row of the file, once.
ryo_language::fills! {
    AnnotationEvaluationItem<I> => ryo_language::AnnotationEvaluation, file('f, PythonFile<'f, I>) readers(readers: crate::domain::keyed_rows::interface::ReadNames) |file, words, rows_out| {
        /// One row of the relation.
        type Out = <ryo_language::AnnotationEvaluation as ryo_language::RelationsItem>::Row;
        if file.syntax.completeness.syntax != ryo_language::SyntaxCompleteness::Complete {
            rows_out.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
        } else if file.evaluations.has_annotation(file.syntax.table) == ryo_language::Flag::Raised {
            let future = file.evaluations.future_annotations(file.syntax.table);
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
                    id: file.nodes.node_cell(&file.syntax, answer.id),
                    root: file.nodes.node_cell(&file.syntax, answer.root),
                    evaluation: readers.names().fixed_word(words, memo, answer.evaluation),
                    mode: readers.names().fixed_word(words, memo, answer.mode),
                    file: number,
                });
            });
        } else {
            // No annotations present in this file.
        }
    }
}
