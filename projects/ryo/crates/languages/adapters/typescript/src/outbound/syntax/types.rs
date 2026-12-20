//! The types of the `syntax` outbound port: plain data with no inherent impl.

use crate::domain::file_view::types::SemanticFacts;

/// Optional output destination for populating semantic facts during a flow pass.
#[derive(Debug)]
pub(crate) enum FlowSemanticsOutput<'a> {
    /// Populate binding facts and semantic early errors in the same pass.
    Collect(&'a mut SemanticFacts),
    /// Skip semantic fact population during the flow pass.
    Skip,
}

impl<'a> From<Option<&'a mut SemanticFacts>> for FlowSemanticsOutput<'a> {
    fn from(value: Option<&'a mut SemanticFacts>) -> Self {
        match value {
            Some(facts) => Self::Collect(facts),
            None => Self::Skip,
        }
    }
}

impl<'a> From<FlowSemanticsOutput<'a>> for Option<&'a mut SemanticFacts> {
    fn from(value: FlowSemanticsOutput<'a>) -> Self {
        match value {
            FlowSemanticsOutput::Collect(facts) => Some(facts),
            FlowSemanticsOutput::Skip => None,
        }
    }
}

/// Optional precomputed semantic facts supplied to regex pattern parsing.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PatternSemantics<'a> {
    /// Precomputed semantic facts for the file.
    Present(&'a SemanticFacts),
    /// No precomputed semantic facts are available.
    Absent,
}

impl<'a> From<Option<&'a SemanticFacts>> for PatternSemantics<'a> {
    fn from(value: Option<&'a SemanticFacts>) -> Self {
        match value {
            Some(facts) => Self::Present(facts),
            None => Self::Absent,
        }
    }
}

impl<'a> From<PatternSemantics<'a>> for Option<&'a SemanticFacts> {
    fn from(value: PatternSemantics<'a>) -> Self {
        match value {
            PatternSemantics::Present(facts) => Some(facts),
            PatternSemantics::Absent => None,
        }
    }
}
