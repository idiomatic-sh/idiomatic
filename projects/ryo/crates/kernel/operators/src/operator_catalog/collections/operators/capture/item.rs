//! Catalog and execution behavior for the capture operator.
use crate::kernels::concepts::capture_kernel::interface::CaptureKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::{CaptureSeparator, StepInputs};
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionarySessionServicePort as _;
use crate::operator_catalog::concepts::capture_dictionary::types::{
    CaptureLookup, CapturedGroups, SlotOrdinal,
};
use crate::operator_catalog::concepts::capture_walk::types::{PathFragment, PatternFragment};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CaptureArguments;
use crate::run::types::RunPhase;
use instrumentation::Instruments as _;
use rustc_hash::FxHashMap;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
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
        let (source, resources, writer) = self.active_io();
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
                    resources,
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
                                writer.project_row(InternalRow::from((&output_columns, at)).0);
                            }
                        } else {
                            for capture in captured.ids.chunks_exact(captures.len()) {
                                writer.project_row(InternalRow::from((
                                    InternalRow::from((&output_columns, at)).0,
                                    ProjectedRow {
                                        kinds: capture.iter().map(|_| CellKind::Symbol),
                                        values: capture
                                            .iter()
                                            .map(|id| u64::from(u32::from(*id)).into()),
                                    },
                                )).0);
                            }
                        }
                    }
                }
                Ok(())
            },
        )
    }
}
