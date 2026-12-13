//! A reader expecting a text view cannot consume an unrelated byte view.
use instrumentation::Off;
use ryo_language::{Demand, Dictionary, FillDispatch as _, FillService, Function, FunctionRow, Rows};

struct Functions<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    Functions<I> => Function, file('f, &'f str) |_file, _words, _rows| {}
}

fn lend_bytes(
    worker: &FillService<Off, ryo_language::CatalogService>,
    bytes: &mut &[u8],
    words: &mut Dictionary<Off>,
    rows: &mut impl Rows<FunctionRow>,
) {
    let _answer = worker.filled::<Functions<Off>>(bytes, words, &Demand::Exists, rows);
}

fn main() {}
