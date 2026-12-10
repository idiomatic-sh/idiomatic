//! Borrow immutable argument storage shared across logical graphs.
use crate::operator_catalog::collections::operators::rows::item::RowsArguments;
use crate::operator_catalog::concepts::arguments::types::{ItemStorage, SelectItem, SharedItems};
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::interface::OperatorCatalog;
use crate::operator_catalog::types::{OperatorCall, OperatorLookup, OperatorWord, SharedRows};

impl From<Vec<SelectItem>> for SharedItems {
    fn from(items: Vec<SelectItem>) -> Self {
        ItemStorage(items.into()).into()
    }
}

/// Borrow the selected output expressions in projection order.
#[must_use = "the projected items retain the authored column order"]
pub fn items(items: &SharedItems) -> &[SelectItem] {
    &items.as_ref().0
}
/// Borrow the literal row source without cloning its cells.
#[must_use = "these arguments describe the shared literal rows"]
pub fn arguments(rows: &SharedRows) -> &RowsArguments {
    &rows.as_ref().0
}

use super::collections::operators;
use crate::operator_catalog::concepts::arguments::types::StepInputs;

use instrumentation::Instruments;
use ryo_table::Shape;
/// Query-language operator metadata and row-free schema calculation.
#[derive(Clone, Debug)]
pub struct OperatorCatalogService<I> {
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<I: Instruments> OperatorCatalogService<I> {
    /// Select the observer used for schema calculations.
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
/// Catalog traversal order used for authoring and validation.
const QUERY_OPERATORS: super::schema::OperatorList = &[
    OperatorName::SpanBetween,
    OperatorName::SpanBounds,
    OperatorName::SourceMatches,
    OperatorName::RenderSyntax,
    OperatorName::FitsRendered,
    OperatorName::Replace,
    OperatorName::OrderedMatch,
    OperatorName::AsOf,
    OperatorName::OrderedDfs,
    OperatorName::Worklist,
    OperatorName::Select,
    OperatorName::Project,
    OperatorName::Extend,
    OperatorName::Join,
    OperatorName::Union,
    OperatorName::Intersection,
    OperatorName::Difference,
    OperatorName::Antijoin,
    OperatorName::GroupCount,
    OperatorName::GroupDigest,
    OperatorName::GroupMin,
    OperatorName::GroupMax,
    OperatorName::GroupOrdinal,
    OperatorName::Capture,
    OperatorName::Words,
    OperatorName::Rank,
    OperatorName::Axis,
    OperatorName::Rows,
    OperatorName::Closure,
    OperatorName::Follow,
    OperatorName::Cycles,
    OperatorName::Order,
    OperatorName::Prefixes,
    OperatorName::SubtreeClass,
];
use operators::interface::OperatorsItem as _;
/// Route catalog operations to the owner of each call.
macro_rules! dispatch {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn spelling(name:OperatorName)->OperatorWord<'static>{match name{OperatorName::Join=>super::constants::JOIN_SPELLING,$(OperatorName::$variant=>$word,)+}.into()}
        pub(crate) fn identity(call:&OperatorCall)->OperatorName{match call{$(OperatorCall::$variant(_)=>operators::$module::item::$variant::NAME,)+}}
        fn sources(call:&OperatorCall)->StepInputs{match call{$(OperatorCall::$variant(arguments)=>operators::$module::item::$variant::inputs(arguments),)+}}
        pub(crate) fn shape_of(call:&OperatorCall,inputs:&[&Shape])->Result<Shape,OperatorFault>{
            match call{$(OperatorCall::$variant(arguments)=>operators::$module::item::$variant::shape(arguments,inputs),)+}
        }
    }
}
crate::operator_catalog::schema::collection!(dispatch);
impl<I: Instruments> OperatorCatalog for OperatorCatalogService<I> {
    fn operators(&self) -> &'static [OperatorName] {
        QUERY_OPERATORS
    }
    fn word(&self, name: OperatorName) -> OperatorWord<'static> {
        spelling(name)
    }
    fn name(&self, call: &OperatorCall) -> OperatorName {
        identity(call)
    }
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup {
        let query = <&str>::from(word);
        QUERY_OPERATORS
            .iter()
            .copied()
            .find(|n| <&str>::from(spelling(*n)) == query)
            .map_or(OperatorLookup::Unknown, OperatorLookup::Named)
    }
    fn inputs(&self, call: &OperatorCall) -> StepInputs {
        sources(call)
    }
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        let start = self.instruments.enter(super::constants::SHAPE_POINT.into());
        let result = shape_of(call, inputs);
        self.instruments.leave(start, &[]);
        result
    }
}
