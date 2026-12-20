//! Plain data types for structured operator argument parsers.
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::ExtendedValue;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OutputColumn;

/// Ordered output column mappings decoded from a join `output` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputColumns(pub Vec<OutputColumn>);

/// Ordered column extensions decoded from an `extend` `values` map.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtendedValues(pub Vec<ExtendedValue>);

/// Ordered constant rows decoded from a `rows` `from` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConstantRows(pub Vec<ConstantRow>);

/// Ordered sort comparisons decoded from an `order` `by` argument.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrderComparisons(pub Vec<OrderComparison>);
