//! A relation requiring a bound reader rejects a dispatcher without that reader.
use instrumentation::Off;
use ryo_language::{FillService, Function, Instruments};

struct Functions<I>(core::marker::PhantomData<I>);

trait FunctionReader {
    fn visit(&self, source: &str);
}

ryo_language::fills! {
    Functions<I> => Function, file('f, &'f str)
    readers(reader: FunctionReader) |file, _words, _rows| {
        reader.visit(file);
    }
}

ryo_language::require_fill_rows! {
    FillRows, filled {
        function: Function => Functions<I>;
    }
}

fn register<I: Instruments>(_dispatch: impl ProviderRelations<I>) {}

fn main() {
    register(FillService::new(ryo_language::CatalogService, Off));
}
