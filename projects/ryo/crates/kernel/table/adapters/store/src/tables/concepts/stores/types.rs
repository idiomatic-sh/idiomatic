//! Run-wide store factory (`Stores<P, I, B>`), `Send + Sync + Clone`.

use crate::column_pool::interface::ColumnPool;
/// The assigned pool and live budget guard for one worker.
#[derive(Debug)]
pub struct WorkerLease<P: ColumnPool> {
    /// Handle to the worker's share of the column pool.
    pub(in crate::tables) pool: P,
    /// Restore the previous budget when the worker drops.
    pub(in crate::tables) share: P::Share,
}

/// The run's store factory (`Send + Sync + Clone`); cloning shares the run's pool and instruments.
///
/// Worker-local handles (`Store`, `WorkerTable`, `WorkerReader`, `WorkerWriter`, `WorkerFiller`,
/// and `PreparedShape`) are bound to their worker thread and cannot be sent across threads:
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_store::tables::concepts as parts;
/// # type Room = parts::worker_room::service::RoomService<Off>;
/// # type Index = parts::kept_indexes::service::IndexService<Off>;
/// # type Population = parts::population::service::PopulationService<Off, Room, Index>;
/// # type Worker = parts::worker_table::service::TableService<ryo_store::ColumnPoolService<Off>,
/// #     Off, Room, Index, parts::worker_column::service::ColumnService<Off>, Population>;
/// # type Store = ryo_store::tables::service::StoreService<Worker, Off,
/// #     parts::distinct::service::DistinctService<Worker, Off>,
/// #     parts::worker_writer::service::WriterService<Worker, Off>,
/// #     parts::store::service::PackService<Off, Room, Population>,
/// #     parts::prepared_shape::service::ShapeService<Off>,
/// #     parts::answer_rows::service::AnswerService<Off>,
/// #     parts::packed_table::service::ReceiveService<Off>>;
/// fn require_send<T: Send>() {}
/// require_send::<Store>();
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_store::tables::concepts as parts;
/// # type Room = parts::worker_room::service::RoomService<Off>;
/// # type Index = parts::kept_indexes::service::IndexService<Off>;
/// # type Population = parts::population::service::PopulationService<Off, Room, Index>;
/// # type Worker = parts::worker_table::service::TableService<ryo_store::ColumnPoolService<Off>,
/// #     Off, Room, Index, parts::worker_column::service::ColumnService<Off>, Population>;
/// fn require_send<T: Send>() {}
/// require_send::<ryo_store::WorkerTable<Worker>>();
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_store::tables::concepts as parts;
/// # type Room = parts::worker_room::service::RoomService<Off>;
/// # type Index = parts::kept_indexes::service::IndexService<Off>;
/// # type Population = parts::population::service::PopulationService<Off, Room, Index>;
/// # type Worker = parts::worker_table::service::TableService<ryo_store::ColumnPoolService<Off>,
/// #     Off, Room, Index, parts::worker_column::service::ColumnService<Off>, Population>;
/// fn require_send<T: Send>() {}
/// require_send::<ryo_store::WorkerReader<'static, Worker>>();
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_store::tables::concepts as parts;
/// # type Room = parts::worker_room::service::RoomService<Off>;
/// # type Index = parts::kept_indexes::service::IndexService<Off>;
/// # type Population = parts::population::service::PopulationService<Off, Room, Index>;
/// # type Worker = parts::worker_table::service::TableService<ryo_store::ColumnPoolService<Off>,
/// #     Off, Room, Index, parts::worker_column::service::ColumnService<Off>, Population>;
/// fn require_send<T: Send>() {}
/// require_send::<ryo_store::WorkerWriter<Worker>>();
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_store::tables::concepts as parts;
/// # type Room = parts::worker_room::service::RoomService<Off>;
/// # type Index = parts::kept_indexes::service::IndexService<Off>;
/// # type Population = parts::population::service::PopulationService<Off, Room, Index>;
/// # type Worker = parts::worker_table::service::TableService<ryo_store::ColumnPoolService<Off>,
/// #     Off, Room, Index, parts::worker_column::service::ColumnService<Off>, Population>;
/// fn require_send<T: Send>() {}
/// require_send::<ryo_store::WorkerFiller<Worker>>();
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
