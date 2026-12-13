//! Arguments of the capture operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::collections::operators::interface::CaptureKernel;
use crate::operator_catalog::concepts::arguments::types::CaptureSeparator;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;
use crate::run::types::RunPhase;
use instrumentation::Instruments as _;
use ryo_symbols::Lookup as _;
use ryo_table::{CellWord, ColumnRead as _};

/// `capture`: every input row whose text column a pattern matches, with its named captures as columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CaptureArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column matched.
    pub path: ryo_table::ColumnName,
    /// The pattern, with its captures.
    pub pattern: LiteralText,
    /// The captures kept as columns.
    pub captures: Vec<ryo_table::ColumnName>,
    /// `separator`: the characters a `{name}` slot may not hold (a `{*name}` slot may); none given: any.
    pub separator: CaptureSeparator,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &CaptureArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use super::types::{CapturedGroups, PathFragment, PatternFragment, SlotOrdinal, SlotRange};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &CaptureArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.append_fields(
        arguments
            .captures
            .iter()
            .map(|name| name.field(CellKind::Symbol)),
    ))
}

/// Enumerate all valid nonempty UTF-8 slot splits in source order.
pub(super) fn walk<F>(
    pattern: PatternFragment<'_>,
    separators: PathFragment<'_>,
    path: PathFragment<'_>,
    remainder: PathFragment<'_>,
    slots: &mut Vec<SlotRange>,
    each: &mut F,
) where
    F: FnMut(&[SlotRange]),
{
    let (pattern, sep, whole, tail) = (pattern.0, separators.0, path.0, remainder.0);
    let Some(open) = pattern.find('{') else {
        if pattern == tail {
            each(slots);
        }
        return;
    };
    let (literal, after_open) = pattern.split_at(open);
    let crosses = after_open
        .strip_prefix('{')
        .is_some_and(|body| body.starts_with('*'));
    let Some(from) = tail.strip_prefix(literal) else {
        return;
    };
    let rest = after_open
        .split_once('}')
        .map(|(_, after)| after)
        .unwrap_or_default();
    let start = whole.len() - from.len();
    if !rest.contains('{') {
        let Some(end) = from.len().checked_sub(rest.len()) else {
            return;
        };
        if end >= 1
            && let (Some(slot), Some(after)) = (from.get(..end), from.get(end..))
            && after == rest
            && (crosses || !slot.chars().any(|ch| sep.contains(ch)))
        {
            slots.push(SlotRange(start..start + end));
            each(slots);
            let _slot = slots.pop();
        }
        return;
    }
    // Each split must be followed by the next literal. Test its first
    // character so overlapping literals and every valid UTF-8 split survive.
    let limit = if crosses || sep.is_empty() {
        from.len()
    } else {
        from.char_indices()
            .find(|(_, character)| sep.contains(*character))
            .map_or(from.len(), |(offset, _)| offset)
    };
    let mut visit = |offset: ryo_table::Count| {
        let end = usize::from(offset);
        let Some(next_path) = from.get(end..) else {
            return;
        };
        slots.push(SlotRange(start..start + end));
        walk(
            PatternFragment(rest),
            separators,
            path,
            PathFragment(next_path),
            slots,
            each,
        );
        let _slot = slots.pop();
    };
    if rest.starts_with('{') {
        for (end, _) in from.char_indices().skip(1).take_while(|(i, _)| *i <= limit) {
            visit(end.into());
        }
        return;
    }
    if let Some(first) = rest.chars().next() {
        for (end, _) in from.match_indices(first).take_while(|(i, _)| *i <= limit) {
            if end > 0 {
                visit(end.into());
            }
        }
    }
}

/// Locate the requested capture columns once while preparing the step.
fn columns(arguments: &CaptureArguments) -> Vec<Option<SlotOrdinal>> {
    let mut rest = arguments.pattern.as_ref();
    let names: Vec<_> = std::iter::from_fn(|| {
        let (_, slot) = rest.split_once('{')?;
        let (name, tail) = slot.split_once('}')?;
        rest = tail;
        Some(name.trim_start_matches('*'))
    })
    .collect();
    arguments
        .captures
        .iter()
        .map(|name| {
            names
                .iter()
                .position(|&slot| slot == name.as_ref())
                .map(SlotOrdinal)
        })
        .collect()
}

/// Intern each selected group while its source spelling is still borrowed.
fn match_groups(
    arguments: &CaptureArguments,
    separators: PathFragment<'_>,
    text: PathFragment<'_>,
    captures: &[Option<SlotOrdinal>],
    slots: &mut Vec<SlotRange>,
    symbols: &mut impl ryo_symbols::Intern,
) -> CapturedGroups {
    let mut ids = Vec::new();
    let mut count = 0;
    walk(
        PatternFragment(arguments.pattern.as_ref()),
        separators,
        text,
        text,
        slots,
        &mut |spans| {
            count += 1;
            for capture in captures {
                let bytes = capture
                    .and_then(|slot| spans.get(slot.0))
                    .and_then(|range| text.0.as_bytes().get(range.0.clone()))
                    .unwrap_or_default();
                ids.push(symbols.intern(bytes.into()));
            }
        },
    );
    CapturedGroups {
        matches: count.into(),
        ids,
    }
}

item!(Capture, CaptureArguments);

impl<Owner: OperationInstruments> CaptureKernel for Owner {
    type Arguments = CaptureArguments;
    type Phase<'a> = RunPhase<'a>;
    /// Enumerate capture slots and intern the matching spellings for this file.
    fn capture(
        &self,
        arguments: &CaptureArguments,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        phase: &RunPhase<'_>,
        resources: &mut impl Resources,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let captures = columns(arguments);
                let sep = match &arguments.separator {
                    CaptureSeparator::Unwritten => PathFragment::default(),
                    CaptureSeparator::Written(separator) => PathFragment(separator.as_ref()),
                };
                let project = matches!(phase, RunPhase::AfterLastFile(_));
                let path_column = shape.ordinal(&arguments.path)?;
                let file = source.kind(path_column) == CellKind::File;
                let path = source.column(path_column);
                let output_columns = source.all_columns()?;
                let mut cache = rustc_hash::FxHashMap::<CellWord, CapturedGroups>::default();
                let mut recent = std::collections::VecDeque::with_capacity(2);
                let mut slots = Vec::new();
                let mut spelling = Vec::new();
                for at in source.rows().row_numbers()? {
                    let key = path.at(at);
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    if !project && recent.front() == Some(&key) && recent.len() == 2 {
                        recent.swap(0, 1);
                    }
                    if !cache.contains_key(&key) {
                        spelling.clear();
                        if file {
                            let frozen = resources.capture_path(key)?;
                            spelling.extend_from_slice(
                                crate::run::concepts::resources::service::bytes(&frozen).into(),
                            );
                        } else {
                            let identifier = u32::try_from(u64::from(key))
                                .map_err(|_cause| OperatorFault::UnboundCaptureText)?;
                            if identifier == u32::from(resources.absent_word()) {
                                continue;
                            }
                            let symbols = resources.symbols();
                            if u64::from(identifier) >= u64::from(symbols.count()) {
                                return Err(OperatorFault::UnboundCaptureText);
                            }
                            spelling.extend_from_slice(symbols.text(identifier.into()).into());
                        }
                        let Ok(text) = std::str::from_utf8(&spelling) else {
                            continue;
                        };
                        let groups = match_groups(
                            arguments,
                            sep,
                            PathFragment(text),
                            &captures,
                            &mut slots,
                            resources.symbols(),
                        );
                        if !project {
                            if recent.len() == 2
                                && let Some(old) = recent.pop_front()
                            {
                                let _expired = cache.remove(&old);
                            }
                            recent.push_back(key);
                        }
                        let _previous = cache.insert(key, groups);
                    }
                    if let Some(captured) = cache.get(&key) {
                        if captures.is_empty() {
                            for _ in 0..usize::from(captured.matches) {
                                writer.selected(source, &output_columns, at);
                            }
                        } else {
                            for capture in captured.ids.chunks_exact(captures.len()) {
                                writer.with_fields(
                                    source,
                                    &output_columns,
                                    at,
                                    capture.len().into(),
                                    |_| CellKind::Symbol,
                                    |index| {
                                        capture
                                            .get(usize::from(index))
                                            .map_or_else(CellWord::default, |id| {
                                                u64::from(u32::from(*id)).into()
                                            })
                                    },
                                );
                            }
                        }
                    }
                }
                Ok(())
            })
    }
}
