//! Syntax projections selected by the Python provider root.
use crate::domain;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::RowProjection;
use crate::domain::standard_library::service::StandardLibraryService;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::Instruments;

/// Token traversal and row projection for the selected vocabulary.
type Layout<I, W> = domain::layout_facts::service::LayoutFactsService<
    I,
    NodeService,
    domain::token_links::service::TokenLinksService<I, NodeService, W>,
>;

/// Named indentation projection over the same physical layout policy.
type Indentation<I, W> = domain::indent_region::service::IndentRegionService<
    I,
    Layout<I, W>,
    NodeService,
    ryo_language::CellsService,
>;

/// Syntax and vocabulary for all row writers in a linked walk.
fn projection<W>(names: W) -> RowProjection<NodeService, W> {
    RowProjection {
        nodes: NodeService,
        names,
    }
}

/// Select physical token traversal and pairing together.
pub(crate) fn layout_facts<I, W>(names: W, instruments: I) -> Layout<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::layout_facts::service::LayoutFactsService::new(
        NodeService,
        domain::token_links::service::TokenLinksService::new(
            projection(names),
            instruments.clone(),
        ),
        instruments,
    )
}

/// Select the layout scanner used for named indentation rows.
pub(crate) fn indent_region<I, W>(names: W, instruments: I) -> Indentation<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::indent_region::service::IndentRegionService::new(
        layout_facts(names, instruments.clone()),
        NodeService,
        ryo_language::CellsService,
        instruments,
    )
}

/// Bind decoded percent-format projection and grammar flags.
pub(crate) fn format_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::format_syntax::service::FormatSyntaxService::new(projection(names), instruments)
}

/// Bind the literal expression projection.
pub(crate) fn literal_expression_parsing<I, W>(
    names: W,
    instruments: I,
) -> domain::literal_expression_parsing::service::LiteralExpressionParsingService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::literal_expression_parsing::service::LiteralExpressionParsingService::new(
        projection(names),
        instruments,
    )
}

/// Bind annotation classification and projection.
pub(crate) fn semantic_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::semantic_syntax::service::SemanticSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::semantic_syntax::service::SemanticSyntaxService::new(projection(names), instruments)
}

/// Bind name facts to the provider kit.
pub(crate) fn name_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::NameFacts
where
    I: Instruments,
{
    NameFactsService::new(NodeService, instruments)
}

/// Bind standard library to the provider kit.
pub(crate) fn standard<I>(
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::StandardLibrary
where
    I: Instruments,
{
    StandardLibraryService::new(NodeService, name_facts(instruments.clone()), instruments)
}
