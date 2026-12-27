//! fills_by_key: the compiler accepts this.
use instrumentation::Off;
use ryo_language::author::types::SyntaxCompleteness;

use ryo_language::Demand;
use ryo_language::TextCarriage;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort as KeyedFillDispatch;
use ryo_language::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as KeyedFillItem;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::types::{
    Coverage, FileCompleteness, Fill, FillCompleteness, FillExtent,
};
use ryo_relations::catalog::schema::{TokenLink, TokenLinkColumn, TokenLinkRow};
use ryo_relations::catalog::types::{Column, Relation};
use ryo_relations::cells;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::KindBits;

struct KeyedWalk;

struct KeyedFile {
    file: FileId,
    count: u32,
}

fn link(file: &KeyedFile, source: u32) -> TokenLinkRow {
    TokenLinkRow {
        source: cells::factory::new(Off).node_id(file.file, Position::from(source)),
        target: cells::factory::new(Off).node_id(file.file, Position::from(source + 1_u32)),
        link_kind: Symbol::from(1_u32),
        file: file.file,
        span: ByteSpan {
            start: Offset::from(source),
            end: Offset::from(source + 1_u32),
        },
    }
}

struct Links<I> {
    instruments: I,
}

ryo_language::fills! {
    Links<I> => TokenLink, file<'f>(<KeyedWalk as ryo_language::connection::concepts::fillers::interface::FillersServicePort>::File<'f>) |file, _words, rows| {
        for source in 0_u32..file.count {
            rows.write(link(file, source));
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let at = u32::from(cells::factory::new(Off).node_position(NodeId::from(u64::from(key))));
        if at < file.count {
            rows.write(link(file, at));
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, rows| {
        let at = u32::from(cells::factory::new(Off).node_position(NodeId::from(u64::from(key))));
        if at > 0_u32 && at - 1_u32 < file.count {
            rows.write(link(file, at - 1_u32));
        }
    }
}

impl Fillers for KeyedWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = KeyedFile;
    type Renderer = NoSyntaxRenderer;

    ryo_relations::each_relation!(ryo_language::no_fillers);

    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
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

fn check_keys<T>(_: &T)
where
    T: KeyedFillItem<Relation = TokenLink>,
{
    assert_eq!(
        T::KEYS,
        [
            Column::TokenLink(TokenLinkColumn::Source),
            Column::TokenLink(TokenLinkColumn::Target)
        ]
    );
}

fn selected() -> impl for<'f> KeyedFillBindingServicePort<
    Instruments = Off,
    Relation = TokenLink,
    File<'f> = KeyedFile,
> {
    Links { instruments: Off }
}

fn main() {
    let reader = selected();
    assert_eq!(
        reader.key_columns(),
        &[
            Column::TokenLink(TokenLinkColumn::Source),
            Column::TokenLink(TokenLinkColumn::Target)
        ]
    );
    let selector = ryo_language::walk::factory::new(Off);
    let mut file = KeyedFile {
        file: FileId::from(1_u32),
        count: 3_u32,
    };
    let base = FrozenDictionary::empty();
    let mut words = ryo_symbols::factory::new(
        Off,
        ryo_symbols::lookup::factory::new(Off, ryo_symbols::history::factory::new(Off)),
    )
    .layer(&base);

    let mut whole = Kept::default();
    let fill = {
        let mut bound = ryo_language::fills!(@bind_keyed &reader,&mut whole,&selector);
        check_keys(&bound);
        KeyedFillDispatch::fill_all(
            &mut bound,
            ryo_language::connection::types::FillContext {
                file: &mut file,
                words: &mut words,
            },
        )
    };
    assert_eq!(fill, Fill::Written(FillExtent::Asked));
    assert_eq!(whole.0.len(), 3_usize);

    let mut by_source = Kept::default();
    let key = CellWord::from(u64::from(
        cells::factory::new(Off).node_id(FileId::from(1_u32), Position::from(1_u32)),
    ));
    let fill = KeyedFillDispatch::fill_by_key(
        &mut ryo_language::fills!(@bind_keyed &reader,&mut by_source,&selector),
        ryo_language::connection::types::FillContext {
            file: &mut file,
            words: &mut words,
        },
        ColumnNumber::from(0_u32),
        key,
    );
    assert_eq!(fill, Fill::Written(FillExtent::Asked));
    assert_eq!(by_source.0.len(), 1_usize);
}
