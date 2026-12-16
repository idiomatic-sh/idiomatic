//! Resolve operator names and calculate output schemas with the selected bindings.
use super::collections::operators;
use super::collections::operators::interface::OperatorSelection;
use super::schema::OperatorList;
use super::types::OperatorItems;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::interface::OperatorCatalogServicePort;
use crate::operator_catalog::types::{OperatorCall, OperatorLookup, OperatorName, OperatorWord};
use instrumentation::Instruments;
use operators::interface::{OperatorBindings, OperatorsItem as _};
use ryo_table::table::schema::Shape;

/// Query-language operator metadata and row-free schema calculation.
#[derive(Clone, Debug)]
pub(super) struct OperatorCatalogService<I, Ops> {
    /// Observer supplied by the composition root.
    instruments: I,
    /// Operations for this catalog.
    operators: Ops,
}
impl<I, Ops> OperatorSelection for OperatorCatalogService<I, Ops> {
    type Items = Ops;
    fn selected_operators(&self) -> &Self::Items {
        &self.operators
    }
}
impl<I: Instruments, Ops: OperatorBindings<OperatorCall>> OperatorCatalogService<I, Ops> {
    /// Install the operator collection and observer for schema calculations.
    pub(super) fn new(operators: Ops, instruments: I) -> Self {
        Self {
            instruments,
            operators,
        }
    }
}
/// Catalog traversal order used for authoring and validation.
const QUERY_OPERATORS: OperatorList = &[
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

/// Route catalog operations to the owner of each call.
macro_rules! dispatch {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn spelling(name:OperatorName)->OperatorWord<'static>{match name{OperatorName::Join=>super::constants::JOIN_SPELLING,$(OperatorName::$variant=>$word,)+}.into()}
        impl From<&OperatorCall> for OperatorName {
            fn from(call: &OperatorCall) -> Self {
                match call { $(OperatorCall::$variant(_) => Self::$variant,)+ }
            }
        }
        fn identity(call: &OperatorCall) -> OperatorName {
            match call { $(OperatorCall::$variant(arguments) => operators::$module::factory::new(arguments).name(),)+ }
        }
    }
}
/// Bind the selected item directly for each typed catalog operation.
macro_rules! bindings {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn sources(&self, call: &OperatorCall) -> StepInputs {
            match call { $(OperatorCall::$variant(arguments) => operators::$module::factory::new(arguments).inputs(),)+ }
        }
        fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape,OperatorFault> {
            match call { $(OperatorCall::$variant(arguments) => operators::$module::factory::new(arguments).shape(inputs),)+ }
        }
        fn bind_item(&self, call: &OperatorCall, inputs: &[&Shape])
            -> Result<crate::operator_catalog::types::SelectedRecipe, OperatorFault> {
            match call {
                $(OperatorCall::$variant(arguments) => {
                    let item = operators::$module::factory::new(arguments);
                    item.prepare(inputs)
                },)+
            }
        }
    }
}
crate::operator_catalog::schema::collection!(dispatch);
impl OperatorBindings<OperatorCall> for OperatorItems {
    crate::operator_catalog::schema::collection!(bindings);
}
impl<I: Instruments, Ops: OperatorBindings<OperatorCall>> OperatorCatalogServicePort
    for OperatorCatalogService<I, Ops>
{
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
        self.operators.sources(call)
    }
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        let start = self.instruments.enter(super::constants::SHAPE_POINT.into());
        let result = self.operators.shape_of(call, inputs);
        self.instruments.leave(start, &[]);
        result
    }
}
