//! A whole-relation reader cannot be registered as a keyed reader.
use instrumentation::Off;
use ryo_language::{FillService, Function, Instruments};

struct Functions<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    Functions<I> => Function, file('f, &'f str) |_file, _words, _rows| {}
}

ryo_language::require_fill_rows! {
    KeyedFillItem, filled_keyed {
        function: Function => Functions<I>;
    }
}

fn register<I: Instruments>(_dispatch: impl ProviderRelations<I>) {}

fn main() {
    register(FillService::new(ryo_language::CatalogService, Off));
}
