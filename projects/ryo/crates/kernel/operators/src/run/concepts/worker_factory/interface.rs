//! A worker opens exactly one store from the factory selected by its owner.

use crate::run::types::FileBuffers;
use ryo_table::{StoreFactory, WorkerShare};

/// A worker opens exactly one store from the factory selected by its owner.
pub trait WorkerFactory: StoreFactory {
    /// Open the store on its owner's thread with empty frame and request memo.
    fn open(&self, share: WorkerShare) -> FileBuffers<Self::Store>;
}
