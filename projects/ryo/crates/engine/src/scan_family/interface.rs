//! Types selected for one scan workload.
use crate::host_tables::interface::HostTablesServicePort;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::whole_file_openers::interface::WholeFileOpenersServicePort;
use instrumentation::Instruments;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;
/// Collaborator environment injected into the scan service.
pub trait ScanFamilyServicePort: Sized + Send + Sync {
    /// Host table provider fixed by the composing edge.
    type Host: HostTablesServicePort;
    /// Project table provider fixed by the composing edge.
    type Project: ProjectTablesServicePort<Self::Instruments>;
    /// Table store factory creating one worker store per thread.
    type Stores: StoreFactory + Send + Sync;
    /// Line/column locator cloned once per worker during `open`.
    type Locate: Locate + Clone + Send + Sync;
    /// Static per-language reader opener.
    type Openers: WholeFileOpenersServicePort<Instruments = Self::Instruments> + Send + Sync;
    /// Measuring adapter for `execute.*` points and outcomes.
    type Instruments: Instruments;
    /// Language readers selected for this family of scans.
    fn openers(&self) -> &Self::Openers;
}
