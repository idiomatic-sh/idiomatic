//! Call arguments shared by the reader, parser and operator builder.
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;

/// Owned call argument name stored in a lowered argument bag.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArgKey(pub String);

/// Borrowed call argument name looked up in an argument bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArgKeyRef<'a>(pub &'a str);

/// Borrowed operator spelling for refusal diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorSpelling<'a>(pub &'a str);

/// Whether an argument name is present in a [`GivenArgs`] bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GivenArgPresence {
    /// Argument is present.
    Present,
    /// Argument is absent.
    Absent,
}
/// One lowered call argument before operator parsing.
#[derive(Debug)]
pub struct LoweredArg {
    /// Written argument name.
    pub name: ArgKey,
    /// Either a lowered relation step or a constant value.
    pub value: LoweredArgValue,
}

/// Payload of a lowered call argument.
#[derive(Debug)]
pub enum LoweredArgValue {
    /// A step input.
    Step(StepNumber),
    /// A constant value.
    Constant(PlanConstant),
}

/// Mutable operator argument bag shared with the selected readers and parsers.
///
/// Readers remove each consumed value from `arguments`. Preserve `operator` for
/// diagnostics and `written_inputs` for operators whose input order matters.
/// The builder rejects any arguments left over after constructing a call.
#[derive(Debug)]
pub struct GivenArgs<'a> {
    /// Operator name for refusal diagnostics.
    pub operator: OperatorSpelling<'a>,
    /// Remaining unconsumed arguments in written order.
    pub arguments: Vec<LoweredArg>,
    /// Relation input steps in written order.
    pub written_inputs: Vec<StepNumber>,
}

/// Ordered list of literal text arguments.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiteralTexts(pub Vec<LiteralText>);

/// Ordered list of column names.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnNames(pub Vec<ColumnName>);

/// Ordered lowered call arguments submitted to an operator builder.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct LoweredArgs(pub Vec<LoweredArg>);
