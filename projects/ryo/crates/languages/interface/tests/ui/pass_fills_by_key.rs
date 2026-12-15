//! fills_by_key: the compiler accepts this.
use instrumentation::Off;
use ryo_language::{
    AbsenceCause, ByteSpan, CellWord, Cells as _, CellsService, Column, ColumnNumber, Coverage,
    Demand, Dictionaries as _, FileCompleteness, FileId, FileNotes, Fill, FillCompleteness,
    FillExtent, Fillers, FrozenDictionary, Instruments, KeyedFillDispatch, KeyedFillItem, KindBits,
    Missing, NamedFills, NoSyntaxRenderer, NodeId, Offset, Position, Relation, ReportText, Rows,
    Symbol, SyntaxCompleteness, TableFill, TextCarriage, TokenLink, TokenLinkColumn, TokenLinkRow,
    WalkVocabulary,
};

struct KeyedWalk;

struct KeyedFile {
    file: FileId,
    count: u32,
}

fn link(file: &KeyedFile, source: u32) -> TokenLinkRow {
    TokenLinkRow {
        source: CellsService.node_id(file.file, Position::from(source)),
        target: CellsService.node_id(file.file, Position::from(source + 1_u32)),
        link_kind: Symbol::from(1_u32),
        file: file.file,
        span: ByteSpan {
            start: Offset::from(source),
            end: Offset::from(source + 1_u32),
        },
    }
}

struct Links<I> { instruments: I }

ryo_language::fills! {
    Links<I> => TokenLink, file<'f>(<KeyedWalk as ryo_language::Fillers>::File<'f>) |file, _words, rows| {
        for source in 0_u32..file.count {
            rows.write(link(file, source));
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let at = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        if at < file.count {
            rows.write(link(file, at));
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, rows| {
        let at = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        if at > 0_u32 && at - 1_u32 < file.count {
            rows.write(link(file, at - 1_u32));
        }
    }
}

impl Fillers for KeyedWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments { &Off }
    type File<'f> = KeyedFile;
    type Renderer = NoSyntaxRenderer;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes() -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

#[derive(Default)]
struct Kept(Vec<TokenLinkRow>);

impl Rows<TokenLinkRow> for Kept {
    fn write(&mut self, row: TokenLinkRow) {
        self.0.push(row);
    }

    fn partial(&mut self, _: ReportText<'_>, _: Missing) {}

    fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
}

fn new<I: Instruments>(instruments: I)
    -> impl for<'f> KeyedFillItem<Instruments=I, Relation=TokenLink, File<'f>=KeyedFile>
{
    Links { instruments }
}

fn main() {
    let reader = new(Off);
    assert_eq!(
        <Links<instrumentation::Off> as KeyedFillItem>::KEYS,
        [
            Column::TokenLink(TokenLinkColumn::Source),
            Column::TokenLink(TokenLinkColumn::Target),
        ]
    );
    let mut file = KeyedFile {
        file: FileId::from(1_u32),
        count: 3_u32,
    };
    let base = FrozenDictionary::default();
    let mut words = ryo_symbols::factory::new(Off).layer(&base);

    let mut whole = Kept::default();
    let fill = KeyedFillDispatch::filled_keyed(
        &reader,
        &mut file,
        &mut words,
        &Demand::Exists,
        &mut whole,
    );
    assert_eq!(fill, Fill::Written(FillExtent::Asked));
    assert_eq!(whole.0.len(), 3_usize);

    let mut by_source = Kept::default();
    let key = CellWord::from(u64::from(
        CellsService.node_id(FileId::from(1_u32), Position::from(1_u32)),
    ));
    let fill = KeyedFillDispatch::filled_keyed(
        &reader,
        &mut file,
        &mut words,
        &Demand::Key {
            column: ColumnNumber::from(0_u32),
            key,
        },
        &mut by_source,
    );
    assert_eq!(fill, Fill::Written(FillExtent::Asked));
    assert_eq!(by_source.0.len(), 1_usize);
}
