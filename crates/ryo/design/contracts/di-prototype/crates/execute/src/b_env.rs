//! Shape B: one environment trait names every dependency; the service has one parameter.

use crate::ports::{Findings, Matcher, Screen, scan_file};
use table::StoreFactory;

pub trait Env {
    type Stores: StoreFactory;
    type Screen: Screen;
    type Matcher: Matcher;
}

/// The store a worker of `E` holds.
pub type StoreOf<E> = <<E as Env>::Stores as StoreFactory>::Store;

pub struct ScanService<E: Env> {
    stores: E::Stores,
    screen: E::Screen,
    matcher: E::Matcher,
}

impl<E: Env> ScanService<E> {
    pub fn new(stores: E::Stores, screen: E::Screen, matcher: E::Matcher) -> Self {
        Self { stores, screen, matcher }
    }
    pub fn open(&self) -> Worker<'_, E> {
        Worker { service: self, store: self.stores.worker() }
    }
}

pub struct Worker<'s, E: Env> {
    service: &'s ScanService<E>,
    store: StoreOf<E>,
}

impl<E: Env> Worker<'_, E> {
    pub fn scan(&mut self, file: &str) -> Findings {
        let service = self.service;
        scan_file(&mut self.store, &service.screen, &service.matcher, file)
    }
    pub fn close(self) -> StoreOf<E> {
        self.store
    }
}

#[cfg(test)]
mod tests {
    use super::{Env, ScanService};
    use crate::fixtures::{All, Recording, Todo, TWO_TODOS, two_todo_rows};
    use table::RowCount;

    struct TestEnv;
    impl Env for TestEnv {
        type Stores = Recording;
        type Screen = All;
        type Matcher = Todo;
    }

    #[test]
    fn scan_writes_one_row_per_match_through_the_injected_store() {
        let service = ScanService::<TestEnv>::new(Recording, All, Todo);
        let mut worker = service.open();
        assert_eq!(worker.scan(TWO_TODOS).rows, RowCount(2));
        assert_eq!(worker.close().released, two_todo_rows());
    }
}
