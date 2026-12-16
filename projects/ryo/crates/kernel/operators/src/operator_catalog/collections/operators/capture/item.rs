//! Catalog and execution behavior for the capture operator.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::capture_kernel::interface::CaptureKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::interface::{
    CaptureDictionary, UnaryBindingServicePort,
};
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::{CaptureSeparator, StepInputs};
use crate::operator_catalog::concepts::capture_dictionary::interface::{
    CaptureDictionaryService, CaptureDictionaryServicePort, CaptureTraversal, DictionaryScan,
};
use crate::operator_catalog::concepts::capture_dictionary::types::{
    CaptureLookup, CapturedGroups, SlotOrdinal,
};
use crate::operator_catalog::concepts::capture_walk::interface::{
    CaptureWalkService, CaptureWalkServicePort,
};
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CaptureArguments;
use crate::run::types::RunPhase;
use instrumentation::Instruments as _;
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::collections::VecDeque;

/// The input steps read by this call, in written order.
fn inputs(arguments: &CaptureArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &CaptureArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        arguments.captures.iter().map(|name| ShapeColumn {
            name: name.clone(),
            kind: CellKind::Symbol,
        }),
    )))
}

impl CaptureTraversal for CaptureWalkService {
    type Walk<'a, Visit>
        = CaptureWalkService<PathFragment<'a>, &'a mut Vec<SlotRange>, Visit>
    where
        Visit: FnMut(&[SlotRange]);
}
impl<Visit: FnMut(&[SlotRange])> CaptureWalkServicePort
    for CaptureWalkService<PathFragment<'_>, &mut Vec<SlotRange>, Visit>
{
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count) {
        let (pattern, sep, whole) = (pattern.0, self.separators.0, self.path.0);
        let Some(tail) = whole.get(usize::from(position)..) else {
            return;
        };
        let Some(open) = pattern.find('{') else {
            if pattern == tail {
                (self.each)(self.slots);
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
        // An open-ended final slot consumes the remaining text.
        let rest = after_open
            .split_once('}')
            .map_or(super::constants::EMPTY_CAPTURE, |(_, after)| after);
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
                self.slots.push(SlotRange(start..start + end));
                (self.each)(self.slots);
                let _slot = self.slots.pop();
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
        let mut visit = |offset: Count| {
            let end = usize::from(offset);
            self.slots.push(SlotRange(start..start + end));
            self.walk(PatternFragment(rest), (start + end).into());
            let _slot = self.slots.pop();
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

impl<T: CaptureTraversal> CaptureDictionary for CaptureDictionaryService<T> {
    type Session<'a, File: FileResourcesServicePort + 'a>
        = CaptureDictionaryService<DictionaryScan<'a, Self, File>>
    where
        Self: 'a;
}
impl<T: CaptureTraversal, File: FileResourcesServicePort> CaptureDictionaryServicePort
    for CaptureDictionaryService<DictionaryScan<'_, CaptureDictionaryService<T>, File>>
{
    type Traversal = T;
    fn match_groups(
        &mut self,
        key: CellWord,
        kind: CellKind,
    ) -> Result<CaptureLookup, OperatorFault> {
        let scan = &mut self.0;
        scan.spelling.0.clear();
        if kind == CellKind::File {
            let frozen = scan.resources.capture_path(key)?;
            scan.spelling
                .0
                .extend_from_slice(TextBytes::from(&frozen).into());
        } else {
            let identifier = u32::try_from(u64::from(key))
                .map_err(|_cause| OperatorFault::UnboundCaptureText)?;
            if identifier == u32::from(scan.resources.absent_word()) {
                return Ok(CaptureLookup::Unavailable);
            }
            let symbols = scan.resources.symbols();
            if u64::from(identifier) >= u64::from(TextCount::from(&*symbols)) {
                return Err(OperatorFault::UnboundCaptureText);
            }
            scan.spelling
                .0
                .extend_from_slice(TextBytes::from(&symbols[identifier.into()]).into());
        }
        let Ok(text) = std::str::from_utf8(&scan.spelling.0) else {
            return Ok(CaptureLookup::Unavailable);
        };
        let text = PathFragment(text);
        let mut ids = Vec::new();
        let mut count = 0;
        <Self::Traversal as CaptureTraversal>::Walk::from((
            &scan.policy.0,
            text,
            scan.separators,
            &mut scan.slots,
            |spans: &[SlotRange]| {
                count += 1;
                for capture in scan.captures {
                    // A requested name absent from this match contributes an empty symbol.
                    let bytes = capture
                        .and_then(|slot| spans.get(slot.0))
                        .and_then(|range| text.0.as_bytes().get(range.0.clone()))
                        .unwrap_or(super::constants::EMPTY_CAPTURE.as_bytes());
                    ids.push(scan.resources.intern_word(bytes.into()));
                }
            },
        ))
        .walk(scan.pattern, 0.into());
        Ok(CaptureLookup::Examined(CapturedGroups {
            matches: count.into(),
            ids,
        }))
    }
}

item!(CaptureItem, Capture, CaptureArguments);

impl<'scan, Session> CaptureKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = CaptureArguments;
    type Phase<'a> = RunPhase<'a>;
    /// Enumerate capture slots and intern the matching spellings for this file.
    fn capture(
        &mut self,
        arguments: &CaptureArguments,
        shape: &Shape,
        phase: &RunPhase<'_>,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let io = self.active_io();
        let source = io.source;
        let observer = owner.operation_observer();
        observer.measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let captures = columns(arguments);
                let sep = match &arguments.separator {
                    CaptureSeparator::Unwritten => PathFragment::default(),
                    CaptureSeparator::Written(separator) => PathFragment(separator.as_ref()),
                };
                let project = matches!(phase, RunPhase::AfterLastFile(_));
                let path_column =
                    ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.path))?);
                let kind = source.kind(path_column);
                let path = source.column(path_column);

                let output_columns = source.all_columns()?;
                let mut cache = FxHashMap::<CellWord, CapturedGroups>::default();
                let mut recent = VecDeque::with_capacity(2);
                let scan = (
                    owner.capture_dictionary(),
                    io.resources,
                    PatternFragment(arguments.pattern.as_ref()),
                    sep,
                    captures.as_slice(),
                );
                let mut dictionary =
                    <<Session::Worker as UnaryBindingServicePort>::Dictionary as CaptureDictionary>::Session::from(scan);
                for at in RowNumbers::try_from(source.rows())? {
                    let key = path.at(at);
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    if !project && recent.front() == Some(&key) && recent.len() == 2 {
                        recent.swap(0, 1);
                    }
                    if !cache.contains_key(&key) {
                        let lookup = observer.measure_leaf(
                            concat!(module_path!(), stringify!(::match_groups)).into(),
                            || dictionary.match_groups(key, kind),
                        )?;
                        let CaptureLookup::Examined(groups) = lookup else {
                            continue;
                        };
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
                                io.writer
                                    .project_row(ProjectedRow::from((&output_columns, at)));
                            }
                        } else {
                            for capture in captured.ids.chunks_exact(captures.len()) {
                                io.writer.project_row(ProjectedRow::from((
                                    &output_columns,
                                    at,
                                    ProjectedRow {
                                        kinds: capture.iter().map(|_| CellKind::Symbol),
                                        values: capture
                                            .iter()
                                            .map(|id| u64::from(u32::from(*id)).into()),
                                    },
                                )));
                            }
                        }
                    }
                }
                Ok(())
            },
        )
    }
}
