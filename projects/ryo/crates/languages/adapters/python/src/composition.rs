//! Syntax projections selected by the Python provider root.
use crate::domain;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::RowProjection;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::Instruments;

/// Syntax and vocabulary for all row writers in a linked walk.
fn projection<W>(names: W) -> RowProjection<NodeService, W> {
    RowProjection {
        nodes: NodeService,
        names,
    }
}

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

/// The selected percent-format projection.
type Percent<I, W> = domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>;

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
pub(crate) fn format_syntax<I, W>(names: W, instruments: I) -> Percent<I, W>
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

/// Concrete worker graph selected for Python at the provider root.
pub(crate) type ProviderWalk<I, S, N, B, F, L, R, A, W> = PythonWalk<
    WalkPorts<
        S,
        N,
        I,
        B,
        F,
        L,
        <PythonSemantics as SemanticProvider<I>>::Builder,
        ryo_language::FillService<I, ryo_language::CatalogService, R>,
        A,
        domain::raw_format::service::RawFormatService<I, NodeService, W, Percent<I, W>>,
        Percent<I, W>,
        domain::literal_expression_parsing::service::LiteralExpressionParsingService<
            I,
            NodeService,
            W,
        >,
        W,
        Indentation<I, W>,
    >,
>;
