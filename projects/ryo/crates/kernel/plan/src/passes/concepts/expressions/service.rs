//! Expression and column-mention walks shared across marking passes.

use crate::expansion::constants::{
    DIR_ANCESTOR, DIR_CHILD, DIR_DEEP, DIR_DESCENDANT, DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING,
    DIR_PARENT, DIR_PREVIOUS_SIBLING,
};
use crate::expansion::types::Steps;
use crate::passes::concepts::expressions::types::{ColumnTarget, Mention, ReadAlias};
use crate::passes::constants::LEGACY_COL_TAG;
use hashbrown::HashSet;
use ryo_operators::{
    AliasName, CountedRows, Direction, OperatorCall, OptionalColumn, PlanConstant, PlanExpression,
    SourceAlias, StepInputs, StepNumber,
};

/// Return the recorded input step ordinals referenced by `step` inside `steps`.
pub(crate) fn step_inputs(steps: &Steps, step: StepNumber) -> StepInputs {
    StepInputs(
        steps
            .as_ref()
            .inputs
            .get(usize::from(step))
            .cloned()
            .unwrap_or_default(),
    )
}

/// Convert a plan source alias to a comparable [`ReadAlias`].
pub(crate) fn read_alias(alias: &SourceAlias) -> ReadAlias {
    match alias {
        SourceAlias::Unwritten => ReadAlias::Unaliased,
        SourceAlias::Written(name) => ReadAlias::Named(name.clone()),
    }
}

/// Convert a constant appearing in an alias slot to a [`ReadAlias`].
pub(crate) fn constant_alias(constant: &PlanConstant) -> ReadAlias {
    match constant {
        PlanConstant::Absent => ReadAlias::Unaliased,
        PlanConstant::Text(text) => ReadAlias::Named(AliasName::from(text.as_ref().to_owned())),
        other @ (PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_)) => {
            ReadAlias::Other(other.clone())
        }
    }
}

/// Report whether any column read by `expr` satisfies `reads`.
pub(crate) fn any_column<F>(expr: &PlanExpression, reads: &F) -> Mention
where
    F: Fn(&ReadAlias, &PlanConstant) -> Mention,
{
    let mut found = Mention::Absent;
    columns_read(expr, &mut |alias, name| {
        if reads(alias, name) == Mention::Found {
            found = Mention::Found;
        }
    });
    found
}

/// Walk every column read by `expr` using build 139's exact prototype walk.
pub(crate) fn columns_read<F>(expr: &PlanExpression, seen: &mut F)
where
    F: FnMut(&ReadAlias, &PlanConstant),
{
    match expr {
        PlanExpression::Column(read) => seen(
            &read_alias(&read.alias),
            &PlanConstant::Text(read.column.as_ref().to_owned().into()),
        ),
        PlanExpression::Literal(constant) => constant_columns(constant, seen),
        PlanExpression::Number(_) => {}
        PlanExpression::List(items) => {
            for item in items {
                columns_read(item, seen);
            }
        }
        PlanExpression::Call(call) => {
            for argument in &call.arguments {
                columns_read(argument, seen);
            }
        }
        PlanExpression::Compare(comparison) => {
            columns_read(&comparison.left, seen);
            columns_read(&comparison.right, seen);
        }
        PlanExpression::In(pair)
        | PlanExpression::NotIn(pair)
        | PlanExpression::And(pair)
        | PlanExpression::Or(pair) => {
            columns_read(&pair.left, seen);
            columns_read(&pair.right, seen);
        }
        PlanExpression::Not(inner) => columns_read(inner, seen),
    }
}

/// Walk legacy `["col", name, alias]` constant lists.
fn constant_columns<F>(constant: &PlanConstant, seen: &mut F)
where
    F: FnMut(&ReadAlias, &PlanConstant),
{
    let PlanConstant::List(items) = constant else {
        return;
    };
    match items.first() {
        None => {}
        Some(PlanConstant::Text(head)) if head.as_ref() == LEGACY_COL_TAG => {
            if let (Some(name), Some(alias)) = (items.get(1), items.get(2)) {
                seen(&constant_alias(alias), name);
            }
        }
        Some(_) => {
            for item in items.iter().skip(1) {
                constant_columns(item, seen);
            }
        }
    }
}

/// Collect the distinct aliases read by `expr`.
pub(crate) fn aliases_read(expr: &PlanExpression) -> HashSet<ReadAlias> {
    let mut found = HashSet::new();
    columns_read(expr, &mut |alias, _| {
        let _: bool = found.insert(alias.clone());
    });
    found
}

/// Flatten an `and` tree into its left-to-right conjuncts.
pub(crate) fn conjuncts(expr: &PlanExpression) -> Vec<&PlanExpression> {
    match expr {
        PlanExpression::And(pair) => {
            let mut all = conjuncts(&pair.left);
            all.extend(conjuncts(&pair.right));
            all
        }
        other @ (PlanExpression::Column(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(_)
        | PlanExpression::List(_)
        | PlanExpression::Call(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Or(_)
        | PlanExpression::Not(_)) => vec![other],
    }
}

/// Return the canonical wire spelling of an axis direction.
const fn direction_name(direction: Direction) -> ColumnTarget<'static> {
    ColumnTarget(match direction {
        Direction::Parent => DIR_PARENT,
        Direction::Child => DIR_CHILD,
        Direction::Ancestor => DIR_ANCESTOR,
        Direction::Descendant => DIR_DESCENDANT,
        Direction::NearestAncestor => DIR_NEAREST_ANCESTOR,
        Direction::Deep => DIR_DEEP,
        Direction::PreviousSibling => DIR_PREVIOUS_SIBLING,
        Direction::NextSibling => DIR_NEXT_SIBLING,
    })
}

/// Whether any text argument of `step` equals `column`.
pub(crate) fn mentions_column(step: &OperatorCall, column: ColumnTarget<'_>) -> Mention {
    let matches_col = |candidate: ColumnTarget<'_>| candidate == column;
    let found = match step {
        OperatorCall::Extend(extend) => extend
            .values
            .iter()
            .any(|value| constant_mentions(&value.value, column) == Mention::Found),
        OperatorCall::SpanBetween(between) => [&between.start, &between.end, &between.output]
            .iter()
            .any(|name| matches_col(ColumnTarget(name.as_ref()))),
        OperatorCall::SpanBounds(bounds) => {
            [&bounds.span, &bounds.start_output, &bounds.end_output]
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
        }
        OperatorCall::SourceMatches(matches) => {
            mentions_source_matches(matches, column) == Mention::Found
        }
        OperatorCall::Replace(replace_args) => {
            matches_col(ColumnTarget(replace_args.text.as_ref()))
                || matches_col(ColumnTarget(replace_args.pattern.as_ref()))
                || matches_col(ColumnTarget(replace_args.replacement.as_ref()))
                || matches_col(ColumnTarget(replace_args.output.as_ref()))
        }
        OperatorCall::Capture(capture) => {
            matches_col(ColumnTarget(capture.path.as_ref()))
                || matches_col(ColumnTarget(capture.pattern.as_ref()))
                || capture
                    .captures
                    .iter()
                    .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches!(
                    &capture.separator,
                    ryo_operators::CaptureSeparator::Written(text)
                        if matches_col(ColumnTarget(text.as_ref()))
                )
        }
        OperatorCall::RenderSyntax(render) => {
            matches_col(ColumnTarget(render.node.as_ref()))
                || matches_col(ColumnTarget(render.context.as_ref()))
                || matches_col(ColumnTarget(render.output.as_ref()))
        }
        OperatorCall::FitsRendered(fits) => {
            fits.texts
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || fits
                    .literals
                    .iter()
                    .any(|text| matches_col(ColumnTarget(text.as_ref())))
                || matches_col(ColumnTarget(fits.span.as_ref()))
        }
        OperatorCall::Axis(axis) => matches_col(direction_name(axis.direction)),
        OperatorCall::GroupCount(count) => {
            count
                .keys
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches_col(ColumnTarget(count.count.as_ref()))
                || matches!(
                    &count.distinct,
                    CountedRows::Distinct(name) if matches_col(ColumnTarget(name.as_ref()))
                )
        }
        OperatorCall::GroupOrdinal(ordinal) => {
            ordinal
                .keys
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches_col(ColumnTarget(ordinal.order.as_ref()))
                || matches_col(ColumnTarget(ordinal.output.as_ref()))
        }
        OperatorCall::Base(_)
        | OperatorCall::Select(_)
        | OperatorCall::Union(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Follow(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::Worklist(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::Order(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Words(_)
        | OperatorCall::Rank(_) => false,
    };
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}

/// Whether any text argument of a `source-matches` call equals `column`.
fn mentions_source_matches(
    matches: &ryo_operators::SourceMatchesArguments,
    column: ColumnTarget<'_>,
) -> Mention {
    let matches_col = |candidate: ColumnTarget<'_>| candidate == column;
    let optional = |written: &OptionalColumn| matches!(written, OptionalColumn::Written(name) if matches_col(ColumnTarget(name.as_ref())));
    let found = matches_col(ColumnTarget(matches.span.as_ref()))
        || matches_col(ColumnTarget(matches.pattern.as_ref()))
        || matches_col(ColumnTarget(matches.output.as_ref()))
        || [
            &matches.base_line,
            &matches.line_output,
            &matches.capture,
            &matches.capture_output,
            &matches.capture_text_output,
            &matches.capture_line_output,
        ]
        .into_iter()
        .any(optional)
        || matches
            .capture_texts
            .iter()
            .any(|text| matches_col(ColumnTarget(text.output.as_ref())));
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}

/// Whether `constant` mentions `column` as a text literal in a list or map value.
fn constant_mentions(constant: &PlanConstant, column: ColumnTarget<'_>) -> Mention {
    let found = match constant {
        PlanConstant::Text(text) => text.as_ref() == column.0,
        PlanConstant::List(items) => items
            .iter()
            .any(|item| constant_mentions(item, column) == Mention::Found),
        PlanConstant::Map(entries) => entries
            .iter()
            .any(|entry| constant_mentions(&entry.value, column) == Mention::Found),
        PlanConstant::Number(_) | PlanConstant::Absent => false,
    };
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}
