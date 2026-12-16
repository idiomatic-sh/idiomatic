//! Select a dispatch type once for all of this worker's file and table borrows.
use super::types::UnaryScratch;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort;
use crate::operator_catalog::concepts::capture_dictionary::types::SlotOrdinal;
use crate::operator_catalog::concepts::capture_walk::types::{PathFragment, PatternFragment};
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
use ryo_table::table::types::CellWord;
use ryo_table::table_read::interface::TableReadServicePort;

/// Bind one dictionary lookup session to a worker-selected strategy.
pub trait CaptureDictionary: Sized {
    /// Reuse the same file and slot scratch through a complete column.
    type Session<'a, File: FileResourcesServicePort + 'a>: CaptureDictionaryServicePort
        + From<(
            &'a Self,
            &'a mut File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        )>
    where
        Self: 'a;
}
/// Bind the worker's source occurrence strategy to one output callback.
pub trait OccurrenceSink: Sized {
    /// The compiled expression and file are borrowed for one row.
    type Session<'a, File: FileResourcesServicePort + 'a, Emit>: OccurrenceSinkServicePort
        + From<(&'a Self, &'a Regex, &'a mut File, Emit)>
    where
        Self: 'a,
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}

/// The configured worker determines how a scan is constructed over live resources.
pub trait UnaryBindingServicePort: Sized + GroupWorkerServicePort + ObservationServicePort {
    /// Dictionary strategy selected before opening a file.
    type Dictionary: CaptureDictionary;
    /// Source occurrence strategy selected before opening a file.
    type Occurrences: OccurrenceSink;
    /// Borrow the worker's dictionary strategy.
    fn capture_dictionary(&self) -> &Self::Dictionary;
    /// Borrow the worker's source matching strategy.
    fn occurrence_sink(&self) -> &Self::Occurrences;
    /// Graph index, seeded walk and component edge loans chosen for this worker.
    type Graph: GraphIndexBindingServicePort;
    /// Reuse the selected binding across graph scans.
    fn graph_reads(&self) -> &Self::Graph;

    /// Each dispatch owns one exclusive file, writer and scratch loan.
    type Dispatch<'scan, Source, File, Writer>: UnaryDispatchServicePort<Writer = Writer>
        + From<(
            &'scan Self,
            &'scan Source,
            &'scan mut File,
            &'scan mut Writer,
            UnaryScratch<'scan>,
        )> + 'scan
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}
