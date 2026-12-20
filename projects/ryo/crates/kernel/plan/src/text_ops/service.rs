//! Build span, text and tree operator calls.

use super::constants::POINT_BUILD_TEXT_AND_TREE_CALL;
use crate::arguments::constants::{
    ARG_BASE_LINE, ARG_CAPTURE, ARG_CAPTURE_LINE_OUTPUT, ARG_CAPTURE_OUTPUT,
    ARG_CAPTURE_TEXT_OUTPUT, ARG_CAPTURES, ARG_CHILD, ARG_CONTEXT, ARG_END, ARG_END_OUTPUT,
    ARG_FROM, ARG_ID, ARG_LABEL, ARG_LABELS, ARG_LEAF_LABEL, ARG_LEAVES, ARG_LINE_OUTPUT,
    ARG_LITERALS, ARG_MAX_LINE, ARG_NODE, ARG_OUTPUT, ARG_PARENT, ARG_PATH, ARG_PATTERN,
    ARG_RELATION, ARG_REPLACEMENT, ARG_SEPARATOR, ARG_SPAN, ARG_START, ARG_START_OUTPUT, ARG_STEP,
    ARG_TAB_WIDTH, ARG_TEXT, ARG_TEXTS,
};
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{ArgKeyRef, GivenArgs};
use crate::captures::interface::CapturesServicePort;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::text_ops::interface::TextOpsServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::CaptureArguments;
use ryo_operators::operator_catalog::types::FitsRenderedArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::PrefixesArguments;
use ryo_operators::operator_catalog::types::RenderSyntaxArguments;
use ryo_operators::operator_catalog::types::ReplaceArguments;
use ryo_operators::operator_catalog::types::SourceMatchesArguments;
use ryo_operators::operator_catalog::types::SpanBetweenArguments;
use ryo_operators::operator_catalog::types::SpanBoundsArguments;
use ryo_operators::operator_catalog::types::SubtreeClassArguments;

/// Build span, text and tree operator calls.
#[derive(Clone, Debug)]
pub(super) struct TextOpsService<A, P, I> {
    /// Read primitive values in written order.
    arguments: A,
    /// Decode optional named capture bindings.
    parsers: P,
    /// The recorder selected by the composition root.
    instruments: I,
}

impl<A: ArgumentsServicePort, P: CapturesServicePort, I: Instruments> TextOpsService<A, P, I> {
    /// Bind the selected collaborators and recorder for expansion.
    #[must_use = "The selected recorder is only used when the service runs."]
    pub(super) const fn new(arguments: A, parsers: P, instruments: I) -> Self {
        Self {
            arguments,
            parsers,
            instruments,
        }
    }

    /// Build a `source-matches` operator call from consumed arguments.
    fn build_source_matches(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(OperatorCall::SourceMatches(SourceMatchesArguments {
            from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
            span: self.arguments.take_column(given, ArgKeyRef(ARG_SPAN))?,
            base_line: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_BASE_LINE))?,
            pattern: self.arguments.take_text(given, ArgKeyRef(ARG_PATTERN))?,
            output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            line_output: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_LINE_OUTPUT))?,
            capture: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_CAPTURE))?,
            capture_output: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_CAPTURE_OUTPUT))?,
            capture_text_output: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_CAPTURE_TEXT_OUTPUT))?,
            capture_line_output: self
                .arguments
                .take_optional_column(given, ArgKeyRef(ARG_CAPTURE_LINE_OUTPUT))?,
            capture_texts: self.parsers.take_capture_texts(given)?.into(),
        }))
    }

    /// Build a `subtree-class` operator call from consumed arguments.
    fn build_subtree_class(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(OperatorCall::SubtreeClass(SubtreeClassArguments {
            from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
            relation: self.arguments.take_step(given, ArgKeyRef(ARG_RELATION))?,
            labels: self.arguments.take_step(given, ArgKeyRef(ARG_LABELS))?,
            leaves: self.arguments.take_step(given, ArgKeyRef(ARG_LEAVES))?,
            label: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_LABEL))?
                .into(),
            leaf_label: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_LEAF_LABEL))?
                .into(),
            step: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_STEP))?
                .into(),
            output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            id: self.arguments.take_column(given, ArgKeyRef(ARG_ID))?,
            parent: self.arguments.take_column(given, ArgKeyRef(ARG_PARENT))?,
            child: self.arguments.take_column(given, ArgKeyRef(ARG_CHILD))?,
        }))
    }
}

impl<A: ArgumentsServicePort, P: CapturesServicePort, I: Instruments> TextOpsServicePort
    for TextOpsService<A, P, I>
{
    fn build_text_and_tree_call(
        &self,
        given: &mut GivenArgs<'_>,
        op_name: OperatorName,
    ) -> Result<OperatorCall, PlanLoweringError> {
        // Retain the clock recorded with existing captures across the source move.
        let point = POINT_BUILD_TEXT_AND_TREE_CALL.into();
        self.instruments.measure(point, || {
            Ok(match op_name {
                OperatorName::SpanBounds => OperatorCall::SpanBounds(SpanBoundsArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    span: self.arguments.take_column(given, ArgKeyRef(ARG_SPAN))?,
                    start_output: self
                        .arguments
                        .take_column(given, ArgKeyRef(ARG_START_OUTPUT))?,
                    end_output: self
                        .arguments
                        .take_column(given, ArgKeyRef(ARG_END_OUTPUT))?,
                }),
                OperatorName::SpanBetween => OperatorCall::SpanBetween(SpanBetweenArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    start: self.arguments.take_column(given, ArgKeyRef(ARG_START))?,
                    end: self.arguments.take_column(given, ArgKeyRef(ARG_END))?,
                    output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::Replace => OperatorCall::Replace(ReplaceArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    text: self.arguments.take_column(given, ArgKeyRef(ARG_TEXT))?,
                    pattern: self.arguments.take_text(given, ArgKeyRef(ARG_PATTERN))?,
                    replacement: self
                        .arguments
                        .take_text(given, ArgKeyRef(ARG_REPLACEMENT))?,
                    output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::SourceMatches => self.build_source_matches(given)?,
                OperatorName::Capture => OperatorCall::Capture(CaptureArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    path: self.arguments.take_column(given, ArgKeyRef(ARG_PATH))?,
                    pattern: self.arguments.take_text(given, ArgKeyRef(ARG_PATTERN))?,
                    captures: self
                        .arguments
                        .take_columns(given, ArgKeyRef(ARG_CAPTURES))?
                        .0,
                    separator: self
                        .arguments
                        .take_capture_separator(given, ArgKeyRef(ARG_SEPARATOR))?,
                }),
                OperatorName::FitsRendered => OperatorCall::FitsRendered(FitsRenderedArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    texts: self.arguments.take_columns(given, ArgKeyRef(ARG_TEXTS))?.0,
                    literals: self.arguments.take_texts(given, ArgKeyRef(ARG_LITERALS))?.0,
                    span: self.arguments.take_column(given, ArgKeyRef(ARG_SPAN))?,
                    max_line: self.arguments.take_whole(given, ArgKeyRef(ARG_MAX_LINE))?,
                    tab_width: self.arguments.take_whole(given, ArgKeyRef(ARG_TAB_WIDTH))?,
                }),
                OperatorName::RenderSyntax => OperatorCall::RenderSyntax(RenderSyntaxArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    node: self.arguments.take_column(given, ArgKeyRef(ARG_NODE))?,
                    context: self.arguments.take_text(given, ArgKeyRef(ARG_CONTEXT))?,
                    output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::Prefixes => OperatorCall::Prefixes(PrefixesArguments {
                    from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                    text: self.arguments.take_column(given, ArgKeyRef(ARG_TEXT))?,
                    separator: self.arguments.take_text(given, ArgKeyRef(ARG_SEPARATOR))?,
                    output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
                }),
                OperatorName::SubtreeClass => self.build_subtree_class(given)?,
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
