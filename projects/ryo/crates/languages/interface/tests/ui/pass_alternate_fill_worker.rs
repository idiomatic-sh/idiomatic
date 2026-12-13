//! Two independent dispatchers for the same registered relation.
use instrumentation::Off;
use ryo_language::{
    CatalogMembership, Column, Count, Demand, Dictionaries as _, Dictionary, DictionaryFactory,
    Fill, FillDispatch, FillExtent, FillItem, FillRows, FillService, FrozenDictionary, Function,
    FunctionRow, KeyedFillItem, RelationsItem, Rows,
};

struct Functions<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    Functions<I> => Function, file('f, Vec<FunctionRow>) |file, _words, rows| {
        for row in file.iter().copied() {
            rows.write(row);
        }
    }
}

ryo_language::require_fill_rows! {
    FillRows, filled {
        function: Function => Functions<I>;
    }
}

/// Always materialize the complete input, including for keyed requests.
struct FullScan {
    recorder: Off,
    calls: std::cell::Cell<usize>,
}

impl FillDispatch for FullScan {
    type Recorder = Off;
    type Readers = ();
    fn readers(&self) -> &() {
        &()
    }
    fn instruments(&self) -> &Off {
        &self.recorder
    }

    fn key_ordinal(&self, declared: &[Column], requested: Column) -> Count {
        Count::from(
            declared
                .iter()
                .position(|c| *c == requested)
                .map_or(0, |n| n + 1),
        )
    }

    fn filled<I>(
        &self,
        file: &mut I::File<'_>,
        words: &mut Dictionary<I::Instruments>,
        _: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        Self: FillRows<I>,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        self.fill(file, words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn filled_keyed<I>(
        &self,
        file: &mut I::File<'_>,
        words: &mut Dictionary<I::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<<I::Relation as RelationsItem>::Row>,
    ) -> Fill
    where
        I: FillItem,
        Self: KeyedFillItem<I>,
        CatalogMembership: From<[I::Relation; 0]>,
    {
        self.filled::<I>(file, words, demand, rows)
    }
}

impl FillRows<Functions<Off>> for FullScan {
    fn fill(
        &self,
        file: &mut Vec<FunctionRow>,
        _: &mut Dictionary<Off>,
        rows: &mut impl Rows<FunctionRow>,
    ) {
        self.calls.set(self.calls.get() + 1);
        for row in file.iter().copied() {
            rows.write(row);
        }
    }
}

struct Sink;
impl Rows<FunctionRow> for Sink {
    fn write(&mut self, _: FunctionRow) {}
    fn partial(&mut self, _: ryo_language::ReportText<'_>, _: ryo_language::Missing) {}
    fn partial_at(
        &mut self,
        _: ryo_language::FileId,
        _: ryo_language::ReportText<'_>,
        _: ryo_language::Missing,
    ) {
    }
}

fn run(dispatch: &impl ProviderRelations<Off>) -> Fill {
    let mut words = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    dispatch.filled::<Functions<Off>>(&mut Vec::new(), &mut words, &Demand::Exists, &mut Sink)
}

fn main() {
    let selected = FullScan {
        recorder: Off,
        calls: std::cell::Cell::new(0),
    };
    assert_eq!(run(&selected), Fill::Written(FillExtent::Whole));
    assert_eq!(selected.calls.get(), 1);
    let standard = FillService::new(ryo_language::CatalogService, Off);
    assert_eq!(run(&standard), Fill::Written(FillExtent::Asked));
}
