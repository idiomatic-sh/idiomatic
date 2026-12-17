//! Forward the scan policies selected by the caller.
use crate::scan::concepts::demand::interface::DemandServicePort;
use crate::scan::concepts::file_lend::interface::FileLendServicePort;
use crate::scan::concepts::file_visit::interface::FileVisitServicePort;
use crate::scan_family::interface::ScanFamilyServicePort;
use crate::scan::interface::ScanServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Bind file admission, preparation, delivery, reader selection and recording for one scan.
pub fn new<E, Demand, Visit, Lend>(
    demand: Demand,
    visit: Visit,
    lend: Lend,
    family: E,
    instruments: E::Instruments,
) -> impl ScanServicePort<
    Instruments = E::Instruments,
    Store = <E::Stores as StoreFactory>::Store,
    Host = E::Host,
    Project = E::Project,
>
where
    E: ScanFamilyServicePort,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
{
    crate::scan::factory::new::<E, _, _, _>(demand, visit, lend, family, instruments)
}
