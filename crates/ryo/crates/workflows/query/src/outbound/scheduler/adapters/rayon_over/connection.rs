//! Connection trait bridging caller-owned `rayon::ThreadPool` handles into
//! `scheduler::factory::rayon_over` without leaking `rayon` imports outside `adapters/rayon_over`.

use rayon::ThreadPool;

/// Implemented automatically for every `P: AsRef<rayon::ThreadPool> + Send + Sync`.
pub trait PoolConnection: Send + Sync {
    /// Borrows the caller-supplied Rayon thread pool.
    fn pool(&self) -> &ThreadPool;
}

impl<P> PoolConnection for P
where
    P: AsRef<ThreadPool> + Send + Sync,
{
    fn pool(&self) -> &ThreadPool {
        self.as_ref()
    }
}
