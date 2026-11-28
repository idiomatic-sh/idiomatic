//! Shape A: one generic parameter per dependency.

use crate::ports::{Findings, Matcher, Screen, scan_file};
use table::StoreFactory;

pub struct ScanService<St, Sc, M> {
    stores: St,
    screen: Sc,
    matcher: M,
}

impl<St: StoreFactory, Sc: Screen, M: Matcher> ScanService<St, Sc, M> {
    pub fn new(stores: St, screen: Sc, matcher: M) -> Self {
        Self { stores, screen, matcher }
    }
    /// Once per worker, on the worker's thread: the worker's own store is made here.
    pub fn open(&self) -> Worker<'_, St, Sc, M> {
        Worker { service: self, store: self.stores.worker() }
    }
}

pub struct Worker<'s, St: StoreFactory, Sc, M> {
    service: &'s ScanService<St, Sc, M>,
    store: St::Store,
}

impl<St: StoreFactory, Sc: Screen, M: Matcher> Worker<'_, St, Sc, M> {
    /// Once per file: takes only the file.
    pub fn scan(&mut self, file: &str) -> Findings {
        let service = self.service;
        scan_file(&mut self.store, &service.screen, &service.matcher, file)
    }
    /// Gives the store back (today's `ScanScratch::close`).
    pub fn close(self) -> St::Store {
        self.store
    }
}

#[cfg(test)]
mod tests {
    use super::ScanService;
    use crate::fixtures::{All, Recording, Todo, TWO_TODOS, two_todo_rows};
    use table::RowCount;

    #[test]
    fn scan_writes_one_row_per_match_through_the_injected_store() {
        let service = ScanService::new(Recording, All, Todo);
        let mut worker = service.open();
        assert_eq!(worker.scan(TWO_TODOS).rows, RowCount(2));
        assert_eq!(worker.close().released, two_todo_rows());
    }
}
