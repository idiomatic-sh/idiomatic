//! Plain timed loops, best of 7: 10M cell reads static vs dyn, and a whole scan per shape.
//! Run: cargo run --release -p edge --bin bench

use execute::ports::{checksum, checksum_dyn};
use execute::{a_generic, b_env, c_dyn};
use edge::{ColumnEnv, Needle, NonBlank, RowEnv};
use std::hint::black_box;
use std::time::{Duration, Instant};
use store::{ColumnStores, RowStores};
use table::{CellWord, ColumnCount, DynTables, StoreFactory, TableWrite, Tables};

const ROWS: usize = 1_000;
const PASSES: usize = 2_500; // 1,000 rows x 4 columns x 2,500 passes = 10M cell reads
const RUNS: usize = 7;

fn best(mut f: impl FnMut() -> u64) -> (Duration, u64) {
    let mut out = (Duration::MAX, 0);
    for _ in 0..RUNS {
        let start = Instant::now();
        let value = f();
        out = (out.0.min(start.elapsed()), value);
    }
    out
}

fn filled<T: Tables>(store: &mut T) -> T::Table {
    let mut writer = store.write(ColumnCount(4));
    for row in 0..ROWS as u64 {
        writer.row(&[CellWord(row), CellWord(row * 3), CellWord(row ^ 7), CellWord(1)]);
    }
    writer.finish()
}

fn reads<F: StoreFactory>(name: &str, stores: F)
where
    F::Store: 'static,
    <F::Store as Tables>::Table: 'static,
    <F::Store as Tables>::Writer: 'static,
{
    let mut store = stores.worker();
    let table = filled(&mut store);
    let (a, sa) = best(|| (0..PASSES).map(|_| checksum(black_box(Tables::read(&store, &table))).checksum).fold(0, u64::wrapping_add));
    let mut boxed: Box<dyn DynTables> = Box::new(stores.worker());
    let mut writer = boxed.write(ColumnCount(4));
    for row in 0..ROWS as u64 {
        writer.row(&[CellWord(row), CellWord(row * 3), CellWord(row ^ 7), CellWord(1)]);
    }
    let dyn_table = writer.finish();
    let reader = boxed.read(&dyn_table).expect("own table");
    let (c, sc) = best(|| (0..PASSES).map(|_| checksum_dyn(black_box(&*reader)).checksum).fold(0, u64::wrapping_add));
    assert_eq!(sa, sc);
    println!("reads  {name:7} A {:>6.2} ms  C {:>6.2} ms  C/A {:.2}x  ({:.2} vs {:.2} ns/cell)", ms(a), ms(c), ratio(c, a), ns_cell(a), ns_cell(c));
}

fn scans(name: &str, a: impl Fn(&str) -> u64, b: impl Fn(&str) -> u64, c: impl Fn(&str) -> u64) {
    let file: String = (0..2_500_000).map(|l| format!("x TODO {l}\n")).collect(); // 2.5M rows, 10M cells written and read
    let (ta, va) = best(|| a(&file));
    let (tb, vb) = best(|| b(&file));
    let (tc, vc) = best(|| c(&file));
    assert!(va == vb && vb == vc);
    println!("scan   {name:7} A {:>6.1} ms  B {:>6.1} ms  C {:>6.1} ms  C/A {:.2}x", ms(ta), ms(tb), ms(tc), ratio(tc, ta));
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}
fn ratio(x: Duration, y: Duration) -> f64 {
    x.as_secs_f64() / y.as_secs_f64()
}
fn ns_cell(d: Duration) -> f64 {
    d.as_secs_f64() * 1e9 / (ROWS * 4 * PASSES) as f64
}

fn main() {
    reads("rows", RowStores);
    reads("columns", ColumnStores);
    let sa = a_generic::ScanService::new(RowStores, NonBlank, Needle("TODO"));
    let sb = b_env::ScanService::<RowEnv>::new(RowStores, NonBlank, Needle("TODO"));
    let sc = c_dyn::ScanService::new(Box::new(RowStores), Box::new(NonBlank), Box::new(Needle("TODO")));
    let (mut wa, mut wb, mut wc) = (sa.open(), sb.open(), sc.open());
    let (wa, wb, wc) = (std::cell::RefCell::new(&mut wa), std::cell::RefCell::new(&mut wb), std::cell::RefCell::new(&mut wc));
    scans("rows", |f| wa.borrow_mut().scan(f).checksum, |f| wb.borrow_mut().scan(f).checksum, |f| wc.borrow_mut().scan(f).checksum);
    let sa = a_generic::ScanService::new(ColumnStores, NonBlank, Needle("TODO"));
    let sb = b_env::ScanService::<ColumnEnv>::new(ColumnStores, NonBlank, Needle("TODO"));
    let sc = c_dyn::ScanService::new(Box::new(ColumnStores), Box::new(NonBlank), Box::new(Needle("TODO")));
    let (mut wa, mut wb, mut wc) = (sa.open(), sb.open(), sc.open());
    let (wa, wb, wc) = (std::cell::RefCell::new(&mut wa), std::cell::RefCell::new(&mut wb), std::cell::RefCell::new(&mut wc));
    scans("columns", |f| wa.borrow_mut().scan(f).checksum, |f| wb.borrow_mut().scan(f).checksum, |f| wc.borrow_mut().scan(f).checksum);
}
