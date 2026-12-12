//! Parsed annotation expressions retain their host, context, and physical mapping.
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use ryo_language::TreeRead as _;

use crate::domain::semantic_syntax::constants::{DEFERRED_CONTEXT, EXACT_MAPPING, HOST_MAPPING};

/// Reads each enabled annotation expression once, from the native module root. It reads what completion adds, so it is
/// `expanded`: a request that wants it has the annotations expanded. Expanded elements hold no module, so it still reads once.
pub(crate) struct EmbeddedExpressionItem<I>(core::marker::PhantomData<I>);

// The engine fills `embedded-expression` from the walked file: every row of the file, once. The walk embeds the expression of a
// string only where the language reads the string as a type expression, so every segment it wrote is a row.
ryo_language::fills! {
    EmbeddedExpressionItem<I> => ryo_language::EmbeddedExpression, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::EmbeddedExpression as ryo_language::RelationsItem>::Row;
        let memo = &mut file.model.words.get_mut().fixed;
        let segments = file.syntax.tree.segments;
        for segment in segments {
            let span = (file.syntax.table).span_of(segment.root);
            rows.write(Row {
                root: ryo_language::Cells::node_id(&ryo_language::CellsService, file.syntax.file, segment.root),
                host: ryo_language::Cells::node_id(&ryo_language::CellsService, file.syntax.file, NodeService.table_id(segments, segment.host)),
                context: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(DEFERRED_CONTEXT)),
                mapping: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(match segment.mapping {
                    ryo_language::EmbeddedMapping::Exact(_) => EXACT_MAPPING,
                    ryo_language::EmbeddedMapping::WholeHost => HOST_MAPPING,
                })),
                file: file.syntax.file,
                span: ryo_language::ByteSpan { start: span.start, end: span.end },
            });
        }
    }
}
