//! Run-wide store factory (`Stores<P, I, B>`), `Send + Sync + Clone`.

use crate::column_pool::interface::ColumnPool;
/// The assigned pool and live budget guard for one worker.
#[derive(Debug)]
pub struct WorkerLease<P: ColumnPool> {
    /// Handle to the worker's share of the column pool.
    pub pool: P,
    /// Restore the previous budget when the worker drops.
    pub share: P::Share,
}

/// The run's store factory (`Send + Sync + Clone`); cloning shares the run's pool and instruments.
///
/// Worker-local handles (`Store`, `WorkerTable`, `WorkerReader`, `WorkerWriter`, `WorkerFiller`,
/// and `PreparedShape`) are bound to their worker thread and cannot be sent across threads:
///
/// ```compile_fail,E0277
/// use ryo_store::tables::concepts::worker_table::interface::FillColumns;
/// use ryo_store::tables::service::StoreService;
/// fn require_send<T: Send>() {}
/// fn check<C:FillColumns>() { require_send::<StoreService<C,instrumentation::Off,(),(),(),(),(),()>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::tables::concepts::worker_table::interface::FillColumns;
/// use ryo_store::{WorkerTable};
/// fn require_send<T: Send>() {}
/// fn check<C:FillColumns+'static>() { require_send::<WorkerTable<C>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::tables::concepts::worker_table::interface::FillColumns;
/// use ryo_store::{WorkerReader};
/// fn require_send<T: Send>() {}
/// fn check<C:FillColumns+'static>() { require_send::<WorkerReader<'static, C>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::tables::concepts::worker_table::interface::FillColumns;
/// use ryo_store::{WorkerWriter};
/// fn require_send<T: Send>() {}
/// fn check<C:FillColumns+'static>() { require_send::<WorkerWriter<C>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::tables::concepts::worker_table::interface::FillColumns;
/// use ryo_store::{WorkerFiller};
/// fn require_send<T: Send>() {}
/// fn check<C:FillColumns+'static>() { require_send::<WorkerFiller<C>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::PreparedShape;
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<PreparedShape>(); }
/// ```
#[derive(Debug, Clone)]
pub struct Stores<P, I, B> {
    /// Shared run-wide column pool cloned into each worker store.
    pub(super) pool: P,
    /// Shared measuring adapter cloned into each worker store.
    pub(super) instruments: I,
    /// The application-selected builder for each worker.
    pub(super) builder: B,
}
