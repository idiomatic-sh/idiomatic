//! Shape C: dependencies boxed at construction, Python-like; no type parameters at all.

use crate::ports::{Findings, Matcher, Screen, WIDTH, answer_row, checksum_dyn};
use table::{DynStoreFactory, DynTables};

pub struct ScanService {
    stores: Box<dyn DynStoreFactory>,
    screen: Box<dyn Screen>,
    matcher: Box<dyn Matcher>,
}

impl ScanService {
    pub fn new(stores: Box<dyn DynStoreFactory>, screen: Box<dyn Screen>, matcher: Box<dyn Matcher>) -> Self {
        Self { stores, screen, matcher }
    }
    pub fn open(&self) -> Worker<'_> {
        Worker { service: self, store: self.stores.worker() }
    }
}

pub struct Worker<'s> {
    service: &'s ScanService,
    store: Box<dyn DynTables>,
}

impl Worker<'_> {
    pub fn scan(&mut self, file: &str) -> Findings {
        let service = self.service;
        let mut writer = self.store.write(WIDTH);
        for (line, text) in file.lines().enumerate() {
            if let Some(column) = service.matcher.find(text).filter(|_| service.screen.keep(text)) {
                writer.row(&answer_row(line, column, text));
            }
        }
        let table = writer.finish();
        let findings = self.store.read(&table).map(|reader| checksum_dyn(&*reader));
        self.store.release(table);
        findings.unwrap_or(Findings { rows: table::RowCount(0), checksum: 0 })
    }
    pub fn close(self) -> Box<dyn DynTables> {
        self.store
    }
}

#[cfg(test)]
mod tests {
    use super::ScanService;
    use crate::fixtures::{All, Recording, RecordingStore, Todo, TWO_TODOS, two_todo_rows};
    use table::RowCount;

    #[test]
    fn scan_writes_one_row_per_match_through_the_injected_store() {
        let service = ScanService::new(Box::new(Recording), Box::new(All), Box::new(Todo));
        let mut worker = service.open();
        assert_eq!(worker.scan(TWO_TODOS).rows, RowCount(2));
        let store = worker.close().into_any().downcast::<RecordingStore>().expect("the injected fake");
        assert_eq!(store.released, two_todo_rows());
    }
}
