//! Typed operator call builders for span, text, render, prefix, and subtree-class operators.

use crate::expansion::concepts::arguments::service::{
    take_column, take_columns, take_optional_column, take_optional_text, take_step, take_text,
    take_texts, take_whole,
};
use crate::expansion::concepts::parsers::service::take_capture_texts;
use crate::expansion::concepts::state::types::{ArgKeyRef, GivenArgs};
use crate::expansion::constants::{
    ARG_BASE_LINE, ARG_CAPTURE, ARG_CAPTURE_LINE_OUTPUT, ARG_CAPTURE_OUTPUT,
    ARG_CAPTURE_TEXT_OUTPUT, ARG_CAPTURES, ARG_CHILD, ARG_CONTEXT, ARG_END, ARG_END_OUTPUT,
    ARG_FROM, ARG_ID, ARG_LABEL, ARG_LABELS, ARG_LEAF_LABEL, ARG_LEAVES, ARG_LINE_OUTPUT,
    ARG_LITERALS, ARG_MAX_LINE, ARG_NODE, ARG_OUTPUT, ARG_PARENT, ARG_PATH, ARG_PATTERN,
    ARG_RELATION, ARG_REPLACEMENT, ARG_SEPARATOR, ARG_SPAN, ARG_START, ARG_START_OUTPUT, ARG_STEP,
    ARG_TAB_WIDTH, ARG_TEXT, ARG_TEXTS,
};
use crate::lower::types::{PlanLoweringError, WrittenText};
use instrumentation::Instruments;
use ryo_operators::{
    CaptureArguments, CaptureSeparator, FitsRenderedArguments, OperatorCall, OperatorName,
    PrefixesArguments, RenderSyntaxArguments, ReplaceArguments, SourceMatchesArguments,
    SpanBetweenArguments, SpanBoundsArguments, SubtreeClassArguments,
};

/// Resolve span, text and tree transformations.
#[derive(Debug)]
pub(crate) struct TextCalls<I> {
    /// Shared with the expansion service.
    instruments: I,
}

impl<I: Instruments> TextCalls<I> {
    /// Bind this operation to the selected instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Build span, regex, capture, render, prefixes, or subtree-class operator calls.
    pub(crate) fn build_text_and_tree_call(
        &self,
        given: &mut GivenArgs<'_>,
        op_name: OperatorName,
    ) -> Result<OperatorCall, PlanLoweringError> {
        let point = concat!(module_path!(), stringify!(::build_text_and_tree_call)).into();
        self.instruments.measure(point, || {
            Ok(match op_name {
                OperatorName::SpanBounds => OperatorCall::SpanBounds(SpanBoundsArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    span: take_column(given, ArgKeyRef(ARG_SPAN))?,
                    start_output: take_column(given, ArgKeyRef(ARG_START_OUTPUT))?,
                    end_output: take_column(given, ArgKeyRef(ARG_END_OUTPUT))?,
                }),
                OperatorName::SpanBetween => OperatorCall::SpanBetween(SpanBetweenArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    start: take_column(given, ArgKeyRef(ARG_START))?,
                    end: take_column(given, ArgKeyRef(ARG_END))?,
                    output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::Replace => OperatorCall::Replace(ReplaceArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    text: take_column(given, ArgKeyRef(ARG_TEXT))?,
                    pattern: take_text(given, ArgKeyRef(ARG_PATTERN))?,
                    replacement: take_text(given, ArgKeyRef(ARG_REPLACEMENT))?,
                    output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::SourceMatches => build_source_matches(given)?,
                OperatorName::Capture => OperatorCall::Capture(CaptureArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    path: take_column(given, ArgKeyRef(ARG_PATH))?,
                    pattern: take_text(given, ArgKeyRef(ARG_PATTERN))?,
                    captures: take_columns(given, ArgKeyRef(ARG_CAPTURES))?,
                    separator: match take_optional_text(given, ArgKeyRef(ARG_SEPARATOR))? {
                        Some(sep) => CaptureSeparator::Written(sep),
                        None => CaptureSeparator::Unwritten,
                    },
                }),
                OperatorName::FitsRendered => OperatorCall::FitsRendered(FitsRenderedArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    texts: take_columns(given, ArgKeyRef(ARG_TEXTS))?,
                    literals: take_texts(given, ArgKeyRef(ARG_LITERALS))?,
                    span: take_column(given, ArgKeyRef(ARG_SPAN))?,
                    max_line: take_whole(given, ArgKeyRef(ARG_MAX_LINE))?,
                    tab_width: take_whole(given, ArgKeyRef(ARG_TAB_WIDTH))?,
                }),
                OperatorName::RenderSyntax => OperatorCall::RenderSyntax(RenderSyntaxArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    node: take_column(given, ArgKeyRef(ARG_NODE))?,
                    context: take_text(given, ArgKeyRef(ARG_CONTEXT))?,
                    output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::Prefixes => OperatorCall::Prefixes(PrefixesArguments {
                    from: take_step(given, ArgKeyRef(ARG_FROM))?,
                    text: take_column(given, ArgKeyRef(ARG_TEXT))?,
                    separator: take_text(given, ArgKeyRef(ARG_SEPARATOR))?,
                    output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::SubtreeClass => build_subtree_class(given)?,
                OperatorName::Join
                | OperatorName::Base
                | OperatorName::Select
                | OperatorName::Antijoin
                | OperatorName::AsOf
                | OperatorName::Axis
                | OperatorName::Closure
                | OperatorName::Cycles
                | OperatorName::Difference
                | OperatorName::Extend
                | OperatorName::Follow
                | OperatorName::GroupCount
                | OperatorName::GroupDigest
                | OperatorName::GroupMax
                | OperatorName::GroupMin
                | OperatorName::GroupOrdinal
                | OperatorName::Intersection
                | OperatorName::Order
                | OperatorName::OrderedDfs
                | OperatorName::OrderedMatch
                | OperatorName::Project
                | OperatorName::Rank
                | OperatorName::Rows
                | OperatorName::Union
                | OperatorName::Words
                | OperatorName::Worklist => {
                    return Err(PlanLoweringError::OperatorArgument {
                        operator: WrittenText::from(given.operator.0.to_owned()),
                        argument: WrittenText::from(given.operator.0.to_owned()),
                    });
                }
            })
        })
    }
}

/// Build a `source-matches` operator call from consumed arguments.
fn build_source_matches(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    Ok(OperatorCall::SourceMatches(SourceMatchesArguments {
        from: take_step(given, ArgKeyRef(ARG_FROM))?,
        span: take_column(given, ArgKeyRef(ARG_SPAN))?,
        base_line: take_optional_column(given, ArgKeyRef(ARG_BASE_LINE))?,
        pattern: take_text(given, ArgKeyRef(ARG_PATTERN))?,
        output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
        line_output: take_optional_column(given, ArgKeyRef(ARG_LINE_OUTPUT))?,
        capture: take_optional_column(given, ArgKeyRef(ARG_CAPTURE))?,
        capture_output: take_optional_column(given, ArgKeyRef(ARG_CAPTURE_OUTPUT))?,
        capture_text_output: take_optional_column(given, ArgKeyRef(ARG_CAPTURE_TEXT_OUTPUT))?,
        capture_line_output: take_optional_column(given, ArgKeyRef(ARG_CAPTURE_LINE_OUTPUT))?,
        capture_texts: take_capture_texts(given)?,
    }))
}

/// Build a `subtree-class` operator call from consumed arguments.
fn build_subtree_class(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    Ok(OperatorCall::SubtreeClass(SubtreeClassArguments {
        from: take_step(given, ArgKeyRef(ARG_FROM))?,
        relation: take_step(given, ArgKeyRef(ARG_RELATION))?,
        labels: take_step(given, ArgKeyRef(ARG_LABELS))?,
        leaves: take_step(given, ArgKeyRef(ARG_LEAVES))?,
        label: take_columns(given, ArgKeyRef(ARG_LABEL))?,
        leaf_label: take_columns(given, ArgKeyRef(ARG_LEAF_LABEL))?,
        step: take_columns(given, ArgKeyRef(ARG_STEP))?,
        output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
        id: take_column(given, ArgKeyRef(ARG_ID))?,
        parent: take_column(given, ArgKeyRef(ARG_PARENT))?,
        child: take_column(given, ArgKeyRef(ARG_CHILD))?,
    }))
}
