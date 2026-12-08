//! Representation conversions for graph storage and its public ordinal types.
use super::{
    BoundGraph, HostedNumber, InputNumber, LogicalGraph, LogicalProgram, ObservationBindingId,
    PreparedProgram, RuleOrdinal,
};

impl From<u32> for HostedNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<HostedNumber> for u32 {
    fn from(value: HostedNumber) -> Self {
        value.0
    }
}

impl From<usize> for InputNumber {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<InputNumber> for usize {
    fn from(value: InputNumber) -> Self {
        value.0
    }
}

impl From<u32> for ObservationBindingId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ObservationBindingId> for u32 {
    fn from(value: ObservationBindingId) -> Self {
        value.0
    }
}

impl From<u32> for RuleOrdinal {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<RuleOrdinal> for u32 {
    fn from(value: RuleOrdinal) -> Self {
        value.0
    }
}

impl<'p> AsRef<LogicalGraph<'p>> for LogicalProgram<'p> {
    fn as_ref(&self) -> &LogicalGraph<'p> {
        &self.0
    }
}

impl<'p> AsMut<LogicalGraph<'p>> for LogicalProgram<'p> {
    fn as_mut(&mut self) -> &mut LogicalGraph<'p> {
        &mut self.0
    }
}

impl AsRef<BoundGraph> for PreparedProgram {
    fn as_ref(&self) -> &BoundGraph {
        &self.0
    }
}

impl AsMut<BoundGraph> for PreparedProgram {
    fn as_mut(&mut self) -> &mut BoundGraph {
        &mut self.0
    }
}
