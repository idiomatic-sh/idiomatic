//! Run-wide store factory (`Stores<P, I>`), `Send + Sync + Clone`.

use crate::column_pool::interface::ColumnPool;
use instrumentation::Instruments;

/// The run's store factory (`Send + Sync + Clone`); cloning shares the run's pool and instruments.
///
/// Worker-local handles (`Store`, `WorkerTable`, `WorkerReader`, `WorkerWriter`, `WorkerFiller`,
/// and `PreparedShape`) are bound to their worker thread and cannot be sent across threads:
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, Store};
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<Store<ColumnPoolService<Off>, Off>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, WorkerTable};
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<WorkerTable<ColumnPoolService<Off>, Off>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, WorkerReader};
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<WorkerReader<'static, ColumnPoolService<Off>, Off>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, WorkerWriter};
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<WorkerWriter<ColumnPoolService<Off>, Off>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, WorkerFiller};
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<WorkerFiller<ColumnPoolService<Off>, Off>>(); }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_store::PreparedShape;
/// fn require_send<T: Send>() {}
/// fn check() { require_send::<PreparedShape>(); }
/// ```
#[derive(Debug)]
pub struct Stores<P, I> {
    /// Shared run-wide column pool cloned into each worker store.
    pub(super) pool: P,
    /// Shared measuring adapter cloned into each worker store.
    pub(super) instruments: I,
}

impl<P: ColumnPool, I: Instruments> Clone for Stores<P, I> {
    fn clone(&self) -> Stores<P, I> {
        Self {
            pool: self.pool.clone(),
            instruments: self.instruments.clone(),
        }
    }
}
