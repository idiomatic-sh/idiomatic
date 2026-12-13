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
pub struct OperatorCatalogService<I, Ops = OperatorItems> {
    /// Observer supplied by the composition root.
    instruments: I,
    /// Operations for this catalog.
    operators: Ops,
}
impl<I, Ops> operators::interface::OperatorSelection for OperatorCatalogService<I, Ops> {
    type Items = Ops;
    fn selected_operators(&self) -> &Self::Items {
        &self.operators
    }
}
impl<I: Instruments, Ops: OperatorBindings<OperatorCall>> OperatorCatalogService<I, Ops> {
    /// Install the operator collection and observer for schema calculations.
    pub fn new(operators: Ops, instruments: I) -> Self {
        Self {
            instruments,
            operators,
        }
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
use operators::interface::{OperatorBindings, OperatorsItem as _};
/// Route catalog operations to the owner of each call.
macro_rules! dispatch {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn spelling(name:OperatorName)->OperatorWord<'static>{match name{OperatorName::Join=>super::constants::JOIN_SPELLING,$(OperatorName::$variant=>$word,)+}.into()}
        pub(crate) fn identity(call:&OperatorCall)->OperatorName{match call{$(OperatorCall::$variant(_)=>operators::$module::item::$variant::NAME,)+}}
        /// The catalog's zero-sized item instances, selected once at construction.
        #[derive(Clone, Debug)]
        pub struct OperatorItems {
            $(#[doc = $word] $module: operators::$module::item::$variant,)+
        }
        impl OperatorItems {
            /// Assemble the closed vocabulary for this owner.
            #[must_use]
            pub const fn all() -> Self {
                Self { $($module: operators::$module::item::$variant,)+ }
            }
        }
        impl OperatorBindings<OperatorCall> for OperatorItems {
            fn sources(&self, call: &OperatorCall) -> StepInputs {
                match call { $(OperatorCall::$variant(arguments) => self.$module.inputs(arguments),)+ }
            }
            fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape,OperatorFault> {
                match call { $(OperatorCall::$variant(arguments) => self.$module.shape(arguments,inputs),)+ }
            }
            fn bind_item(&self, call: &OperatorCall, inputs: &[&Shape], symbols: &mut impl ryo_symbols::Intern)
                -> Result<crate::kernels::concepts::recipe::types::PreparedStep, OperatorFault> {
                match call {
                    $(OperatorCall::$variant(arguments) => {
                        let data = self.$module.prepare(arguments, inputs, symbols)?;
                        Ok(crate::kernels::concepts::select::service::wrap_step(
                            operators::$module::item::$variant::NAME, data,
                        ))
                    },)+
                }
            }
        }
    }
}
crate::operator_catalog::schema::collection!(dispatch);
impl<I: Instruments, Ops: OperatorBindings<OperatorCall>> OperatorCatalog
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

use crate::operator_catalog::concepts::arguments::types::{OutputColumn, Side};
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::table::service::{column_number, columns};
use ryo_table::{CellKind, ColumnName, ColumnNumber, ShapeColumn};
impl<'a> crate::operator_catalog::concepts::input_shapes::interface::InputShapes<'a>
    for [&'a Shape]
{
    fn primary(&self) -> Result<&'a Shape, OperatorFault> {
        self.first().copied().ok_or(OperatorFault::MissingInput)
    }
    fn sided(&self, output: &[OutputColumn]) -> Result<Shape, OperatorFault> {
        let [left, right] = self else {
            return Err(OperatorFault::MissingInput);
        };
        let selected: Result<Vec<_>, _> = output
            .iter()
            .map(|item| {
                let shape = match item.side {
                    Side::Left => left,
                    Side::Right => right,
                };
                shape
                    .named(&item.column)
                    .map(|column| item.name.field(column.kind))
            })
            .collect();
        selected.map(Shape::from)
    }
}

impl crate::operator_catalog::concepts::step_lookup::interface::StepLookup for StepInputs {
    fn by_step<'a>(
        &self,
        shapes: &[&'a Shape],
        step: StepNumber,
    ) -> Result<&'a Shape, OperatorFault> {
        shapes
            .get(usize::from(self.step_position(step)?))
            .copied()
            .ok_or(OperatorFault::MissingInput)
    }
    fn step_position(&self, step: StepNumber) -> Result<SourceOrdinal, OperatorFault> {
        self.0
            .iter()
            .position(|input| *input == step)
            .map(SourceOrdinal::from)
            .ok_or(OperatorFault::MissingInput)
    }
}

impl crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns for Shape {
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault> {
        columns(self)
            .iter()
            .find(|column| &column.name == name)
            .ok_or_else(|| {
                OperatorFault::NoColumnNamed(Box::new(
                    crate::operator_catalog::errors::NoColumnNamedFault {
                        name: name.clone(),
                        shape: self.clone(),
                    },
                ))
            })
    }
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault> {
        names.iter().map(|name| self.named(name).cloned()).collect()
    }
    fn append_fields(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape {
        columns(self)
            .iter()
            .cloned()
            .chain(extra)
            .collect::<Vec<_>>()
            .into()
    }
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault> {
        self.borrowed_ordinal(name.as_ref().into())
    }
    fn borrowed_ordinal(
        &self,
        name: ryo_table::NameText<'_>,
    ) -> Result<ColumnNumber, OperatorFault> {
        column_number(self, name).map_err(|_cause| {
            OperatorFault::NoColumnNamed(Box::new(
                crate::operator_catalog::errors::NoColumnNamedFault {
                    name: <&str>::from(name).to_owned().into(),
                    shape: self.clone(),
                },
            ))
        })
    }
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault> {
        names.iter().map(|name| self.ordinal(name)).collect()
    }
}

impl crate::operator_catalog::concepts::column_field::interface::ColumnField for ColumnName {
    fn field(&self, kind: CellKind) -> ShapeColumn {
        ShapeColumn {
            name: self.clone(),
            kind,
        }
    }
}
