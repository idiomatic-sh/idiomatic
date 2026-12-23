//! Test tables for the file walk contract.
use super::readers::fills::interface::FillsServicePort;
use super::use_case::FillQuality;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::indent_region::interface::IndentProjectionServicePort as _;
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::types::{FixedCatalog, PythonWalk};
use ryo_language::AbsenceCause;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextCarriage;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::interface::SyntaxRenderer;
use ryo_language::connection::concepts::fillers::interface::SyntaxWriter;
use ryo_language::connection::concepts::fillers::types::SyntaxRendering;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

#[cfg(test)]
mod absent_test;
#[cfg(test)]
mod fixed_test;
#[cfg(test)]
mod flow_incomplete_test;
#[cfg(test)]
mod growth_test;
#[cfg(test)]
mod keys_test;
#[cfg(test)]
mod render_named_test;

/// Delegate each relation request to its worker-bound reader over a direct file view.
macro_rules! forward_direct {
    ($view:ty; $( $module:ident: $relation:ident => $contract:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                self.direct().fills.$module::<$view>(file, words, demand, rows)
            }
        )*
    };
}

/// Use the same declared vocabulary when projecting a direct fixture file.
pub(crate) fn fixed_names() -> FixedCatalog {
    super::constants::FIXED_CATALOG
}
/// Materialized file used by ordinary relation readers.
pub(crate) struct DirectFile<'f> {
    /// Indexed syntax for this visit.
    pub(crate) indexed: PythonFile<'f>,
}

impl<'a, 'f> From<&'a mut DirectFile<'f>> for &'a mut PythonFile<'f> {
    fn from(file: &'a mut DirectFile<'f>) -> Self {
        &mut file.indexed
    }
}

impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Render: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
> PythonWalk<I, R, U, Lit, G, Y, Render>
{
    /// Direct readers also serve already indexed views.
    const fn direct(&self) -> &Self {
        self
    }
}
impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Render: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
> SyntaxRenderer<PythonWalk<I, R, U, Lit, G, Y, Render>>
    for PythonWalk<I, R, U, Lit, G, Y, Render>
{
    type Callback = SyntaxWriter<Self>;
    const RENDER: SyntaxRendering<SyntaxWriter<Self>> =
        SyntaxRendering::Supported(|worker, file, request, words| {
            Ok(worker
                .renderer
                .render_file(&file.indexed.syntax, &request, words))
        });
}

impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Render: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
> FillersServicePort for PythonWalk<I, R, U, Lit, G, Y, Render>
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type File<'f>
        = DirectFile<'f>
    where
        Self: 'f;

    type Renderer = Self;

    each_reader!(forward_direct, &mut PythonFile<'_>);
    each_absent!(absent);

    absent! {
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        file.indexed.syntax.completeness.into()
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if matches!(
            relation,
            Relation::BraceFormatField
                | Relation::BraceFormatParse
                | Relation::FormatField
                | Relation::FormatParse
                | Relation::FormatSpecification
                | Relation::LiteralExpressionParse
                | Relation::RawFormatField
                | Relation::RawFormatSegment
        ) {
            Coverage::Absent(AbsenceCause::NotYetRead)
        } else {
            self.fills.coverage(relation)
        }
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        FillQuality(file.indexed.syntax.completeness, file.indexed.target).into()
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(U::Projection::from((&worker.indentation, &mut **sink))
                            .fill(
                                &file.indexed.syntax,
                                &mut file.indexed.buffers.regions,
                                &mut file.indexed.buffers.open_regions,
                                request.words,
                            )));
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                } else {
                    results.push(Err(WalkError::Unsupported));
                }
            }
            results
        })
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        syntax_types::kind_of(kind).into()
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.vocabulary.vocabulary()
    }
}
