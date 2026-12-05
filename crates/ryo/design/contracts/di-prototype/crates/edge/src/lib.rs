//! The edge: the one place that names a concrete store. Swapping rows for columns is a change
//! here only; `execute` is never touched (it does not even depend on `store`).

use execute::{Findings, Matcher, Screen, a_generic, b_env, c_dyn};
use std::thread;
use store::{ColumnStores, RowStores};
use table::StoreFactory;

pub const WORKERS: usize = 4;

pub struct NonBlank;
impl Screen for NonBlank {
    fn keep(&self, line: &str) -> bool {
        !line.trim().is_empty()
    }
}
pub struct Needle(pub &'static str);
impl Matcher for Needle {
    fn find(&self, line: &str) -> Option<usize> {
        line.find(self.0)
    }
}

/// Splits `files` over `WORKERS` threads; each thread opens its own worker (and so its own store).
fn per_worker<W>(files: &[String], open: impl Fn() -> W + Sync, scan: impl Fn(&mut W, &str) -> Findings + Sync) -> Vec<Findings> {
    let chunk = files.len().div_ceil(WORKERS).max(1);
    thread::scope(|scope| {
        let workers: Vec<_> = files
            .chunks(chunk)
            .map(|files| {
                let (open, scan) = (&open, &scan);
                scope.spawn(move || {
                    let mut worker = open();
                    files.iter().map(|file| scan(&mut worker, file)).collect::<Vec<_>>()
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

// ---- A: the store is a type argument at the call ----
pub fn run_a<St: StoreFactory>(stores: St, files: &[String]) -> Vec<Findings> {
    let service = a_generic::ScanService::new(stores, NonBlank, Needle("TODO"));
    per_worker(files, || service.open(), |worker, file| worker.scan(file))
}

// ---- B: the store is one line of an environment ----
pub struct RowEnv;
impl b_env::Env for RowEnv {
    type Stores = RowStores;
    type Screen = NonBlank;
    type Matcher = Needle;
}
pub struct ColumnEnv;
impl b_env::Env for ColumnEnv {
    type Stores = ColumnStores; // <- the whole swap
    type Screen = NonBlank;
    type Matcher = Needle;
}
pub fn run_b<E: b_env::Env<Screen = NonBlank, Matcher = Needle>>(stores: E::Stores, files: &[String]) -> Vec<Findings> {
    let service = b_env::ScanService::<E>::new(stores, NonBlank, Needle("TODO"));
    per_worker(files, || service.open(), |worker, file| worker.scan(file))
}

// ---- C: the store is a box chosen at run time ----
pub fn run_c(stores: Box<dyn table::DynStoreFactory>, files: &[String]) -> Vec<Findings> {
    let service = c_dyn::ScanService::new(stores, Box::new(NonBlank), Box::new(Needle("TODO")));
    per_worker(files, || service.open(), |worker, file| worker.scan(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus() -> Vec<String> {
        (0..40).map(|f| (0..50).map(|l| if (f + l) % 3 == 0 { format!("x TODO {l}\n") } else { "\n".into() }).collect()).collect()
    }

    #[test]
    fn every_shape_and_every_store_finds_the_same_rows_on_four_workers() {
        let files = corpus();
        let want = run_a(RowStores, &files);
        assert_eq!(want.iter().map(|f| f.rows.0).sum::<usize>(), 667);
        assert_eq!(run_a(ColumnStores, &files), want);
        assert_eq!(run_b::<RowEnv>(RowStores, &files), want);
        assert_eq!(run_b::<ColumnEnv>(ColumnStores, &files), want);
        assert_eq!(run_c(Box::new(RowStores), &files), want);
        assert_eq!(run_c(Box::new(ColumnStores), &files), want);
    }
}

// ---- a caller that holds the service (what `lint` would be), per shape ----
pub struct LintA<St: StoreFactory, Sc: Screen, M: Matcher> {
    pub scan: a_generic::ScanService<St, Sc, M>,
}
pub struct LintB<E: b_env::Env> {
    pub scan: b_env::ScanService<E>,
}
pub struct LintC {
    pub scan: c_dyn::ScanService,
}
