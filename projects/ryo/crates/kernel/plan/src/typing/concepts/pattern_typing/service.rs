//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.
use crate::typing::concepts::resolve::interface::ResolveServicePort;
use crate::typing::constants::TYPE_REPLACE_POINT;
use crate::typing::types::CallInputs;
use crate::typing::types::StepLabel;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::PatternTypingServicePort;
use crate::arguments::constants::{
    ARG_BASE_LINE, ARG_CAPTURE, ARG_CAPTURE_LINE_OUTPUT, ARG_CAPTURE_OUTPUT,
    ARG_CAPTURE_TEXT_OUTPUT, ARG_CAPTURE_TEXTS, ARG_FROM, ARG_LINE_OUTPUT, ARG_OUTPUT, ARG_PATTERN,
    ARG_REPLACEMENT, ARG_SPAN, ARG_TEXT,
};
use crate::lower::errors::WrittenText;

use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgPresence::Present, ArgWord, CaptureGroup, CapturePresence, ColumnKey, NativeEdges, SlotName,
    TypedStep, TypingState, UniqueArgError,
};
use instrumentation::Instruments;
use regex_syntax::hir::{Hir, HirKind};
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_table::table::types::CellKind;

/// Output column names parsed for `source-matches`.
struct SourceMatchesOutputs {
    /// Required match span column name.
    output: ArgWord,
    /// Optional 1-based match line column name.
    line_output: Option<ArgWord>,
    /// Optional capture span column name.
    cap_span: Option<ArgWord>,
    /// Optional capture text column name.
    cap_text: Option<ArgWord>,
    /// Optional capture 1-based line column name.
    cap_line: Option<ArgWord>,
}

/// Validate patterns and infer the columns produced by matching and replacement.
#[derive(Debug)]
pub(super) struct PatternTypingService<I, ChecksOps, ResolveOps> {
    /// Shared reference and argument policies.
    inputs: CallInputs<ChecksOps, ResolveOps>,

    /// Shared with the typing service.
    instruments: I,
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    PatternTypingService<I, ChecksOps, ResolveOps>
{
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(checks: ChecksOps, resolve: ResolveOps, instruments: I) -> Self {
        Self {
            inputs: CallInputs { checks, resolve },
            instruments,
        }
    }
    /// Validate uniqueness and append output columns for `source-matches`.
    fn append_source_matches_outputs(
        &self,
        fields: &mut Vec<ColumnDescription>,
        call: &Call,
        outputs: SourceMatchesOutputs,
    ) -> Result<(), TypingError> {
        let mut added_names: Vec<&str> = Vec::new();
        for out_name in [
            Some(outputs.output.0.as_str()),
            outputs.line_output.as_ref().map(|col| col.0.as_str()),
            outputs.cap_span.as_ref().map(|col| col.0.as_str()),
            outputs.cap_text.as_ref().map(|col| col.0.as_str()),
            outputs.cap_line.as_ref().map(|col| col.0.as_str()),
        ]
        .into_iter()
        .flatten()
        {
            self.inputs
                .checks
                .ensure_new_column(fields, ColumnKey(out_name), call.span)?;
            if added_names.contains(&out_name) {
                return Err(TypingError::DuplicateOutput {
                    name: WrittenText::from(out_name.to_owned()),
                    span: call.span,
                });
            }
            added_names.push(out_name);
        }
        fields.push(self.inputs.checks.open_col(outputs.output, CellKind::Span));
        if let Some(col) = outputs.line_output {
            fields.push(self.inputs.checks.open_col(col, CellKind::Number));
        }
        if let Some(col) = outputs.cap_span {
            fields.push(self.inputs.checks.open_col(col, CellKind::Span));
        }
        if let Some(col) = outputs.cap_text {
            fields.push(self.inputs.checks.open_col(col, CellKind::Symbol));
        }
        if let Some(col) = outputs.cap_line {
            fields.push(self.inputs.checks.open_col(col, CellKind::Number));
        }
        if let Ok(arg) = self
            .inputs
            .checks
            .find_arg(call, SlotName(ARG_CAPTURE_TEXTS))
            && let ArgumentValue::Map(entries) = &arg.value
        {
            for entry in entries {
                if let ArgumentValue::Text(col) = &entry.value {
                    let col_text: &str = col.as_ref();
                    fields.push(
                        self.inputs
                            .checks
                            .open_col(ArgWord(col_text.to_owned()), CellKind::Symbol),
                    );
                }
            }
        }
        Ok(())
    }
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    PatternTypingServicePort for PatternTypingService<I, ChecksOps, ResolveOps>
{
    /// Type `replace`, validating literal regex syntax.
    fn type_replace(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = TYPE_REPLACE_POINT.into();
        self.instruments.measure(point, || {
            let mut from = self
                .inputs
                .resolve
                .call_input(state, call, SlotName(ARG_FROM))?;
            let text_name = self.inputs.checks.arg_word(call, SlotName(ARG_TEXT))?;
            let text =
                self.inputs
                    .checks
                    .find_column(&from.fields, ColumnKey(&text_name.0), call.span)?;
            if !matches!(text.kind, CellKind::Symbol | CellKind::File) {
                return Err(TypingError::KindMismatch { span: call.span });
            }
            let pattern = self.inputs.checks.arg_word(call, SlotName(ARG_PATTERN))?;
            let _replacement = self
                .inputs
                .checks
                .arg_word(call, SlotName(ARG_REPLACEMENT))?;
            let output = self.inputs.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
            self.inputs
                .checks
                .ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
            drop(
                regex_automata::util::syntax::parse(&pattern.0).map_err(|err| {
                    TypingError::InvalidRegex {
                        reason: WrittenText::from(err.to_string()),
                        span: call.span,
                    }
                })?,
            );
            from.fields
                .push(self.inputs.checks.open_col(output, CellKind::Symbol));
            Ok(TypedStep {
                name: StepLabel::Named(name.clone()),
                fields: from.fields,
                scope: from.scope,
                native_edges: NativeEdges::Other,
            })
        })
    }

    /// Type `source-matches`, validating literal regex syntax and named captures via HIR.
    fn type_source_matches(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let checks = &self.inputs.checks;
        checks.check_unique_args(
            call,
            &[
                SlotName(ARG_FROM),
                SlotName(ARG_SPAN),
                SlotName(ARG_PATTERN),
                SlotName(ARG_OUTPUT),
                SlotName(ARG_BASE_LINE),
                SlotName(ARG_LINE_OUTPUT),
                SlotName(ARG_CAPTURE),
                SlotName(ARG_CAPTURE_OUTPUT),
                SlotName(ARG_CAPTURE_TEXT_OUTPUT),
                SlotName(ARG_CAPTURE_LINE_OUTPUT),
                SlotName(ARG_CAPTURE_TEXTS),
            ],
            UniqueArgError::SourceMatches,
        )?;
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        if from.scope != StepScope::PerFile {
            return Err(TypingError::CrossFileSourceMatches { span: call.span });
        }
        let span_name = checks.arg_word(call, SlotName(ARG_SPAN))?;
        let span_col = checks.find_column(&from.fields, ColumnKey(&span_name.0), call.span)?;
        if span_col.kind != CellKind::Span {
            return Err(TypingError::KindMismatch { span: call.span });
        }
        let pattern = checks.arg_word(call, SlotName(ARG_PATTERN))?;
        let output = checks.arg_word(call, SlotName(ARG_OUTPUT))?;
        let has_base_line = checks.has_call_arg(call, SlotName(ARG_BASE_LINE)) == Present;
        let has_line_output = checks.has_call_arg(call, SlotName(ARG_LINE_OUTPUT)) == Present;
        if has_base_line != has_line_output {
            return Err(TypingError::SourceMatchesLinePair { span: call.span });
        }
        if has_base_line {
            let base_name = checks.arg_word(call, SlotName(ARG_BASE_LINE))?;
            let base_line = checks.find_column(&from.fields, ColumnKey(&base_name.0), call.span)?;
            if base_line.kind != CellKind::Number {
                return Err(TypingError::KindMismatch { span: call.span });
            }
        }
        let line_output = has_line_output
            .then(|| checks.arg_word(call, SlotName(ARG_LINE_OUTPUT)))
            .transpose()?;
        let has_cap = checks.has_call_arg(call, SlotName(ARG_CAPTURE)) == Present;
        let has_cap_out = checks.has_call_arg(call, SlotName(ARG_CAPTURE_OUTPUT)) == Present;
        let has_cap_text = checks.has_call_arg(call, SlotName(ARG_CAPTURE_TEXT_OUTPUT)) == Present;
        let has_cap_line = checks.has_call_arg(call, SlotName(ARG_CAPTURE_LINE_OUTPUT)) == Present;
        if has_cap != has_cap_out
            || (has_cap_text || has_cap_line) && !has_cap
            || has_cap_line && !has_base_line
        {
            return Err(TypingError::SourceMatchesCapturePair { span: call.span });
        }
        let cap_name = has_cap
            .then(|| checks.arg_word(call, SlotName(ARG_CAPTURE)))
            .transpose()?;
        let cap_span = has_cap_out
            .then(|| checks.arg_word(call, SlotName(ARG_CAPTURE_OUTPUT)))
            .transpose()?;
        let cap_text = has_cap_text
            .then(|| checks.arg_word(call, SlotName(ARG_CAPTURE_TEXT_OUTPUT)))
            .transpose()?;
        let cap_line = has_cap_line
            .then(|| checks.arg_word(call, SlotName(ARG_CAPTURE_LINE_OUTPUT)))
            .transpose()?;
        let parsed = regex_automata::util::syntax::parse(&pattern.0).map_err(|err| {
            TypingError::InvalidRegex {
                reason: WrittenText::from(err.to_string()),
                span: call.span,
            }
        })?;
        if let Some(group) = &cap_name
            && names_capture(&parsed, CaptureGroup(&group.0)) == CapturePresence::Missing
        {
            return Err(TypingError::SourceMatchesCaptureMissing {
                name: WrittenText::from(group.0.clone()),
                span: call.span,
            });
        }
        self.append_source_matches_outputs(
            &mut from.fields,
            call,
            SourceMatchesOutputs {
                output,
                line_output,
                cap_span,
                cap_text,
                cap_line,
            },
        )?;
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }
}

/// Check whether a parsed `regex-syntax` HIR defines a named capture group `target`.
fn names_capture(pattern: &Hir, target: CaptureGroup<'_>) -> CapturePresence {
    let mut pending = vec![pattern];
    while let Some(hir) = pending.pop() {
        match hir.kind() {
            HirKind::Capture(capture) => {
                if capture.name.as_deref() == Some(target.0) {
                    return CapturePresence::Found;
                }
                pending.push(&capture.sub);
            }
            HirKind::Repetition(repetition) => pending.push(&repetition.sub),
            HirKind::Concat(parts) | HirKind::Alternation(parts) => pending.extend(parts.iter()),
            HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => {}
        }
    }
    CapturePresence::Missing
}
