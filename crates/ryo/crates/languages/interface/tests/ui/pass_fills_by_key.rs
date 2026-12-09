//! fills_by_key: the compiler accepts this.

use ryo_language::{
    AbsenceCause, ByteSlice, ByteSpan, Bytes, CellWord, Cells as _, CellsService, Column,
    ColumnNumber, Connection as _, ConnectionService, Coverage, Demand, Dictionary,
    FileCompleteness, FileId, FileRows, FileTree, Fill, FillCompleteness, FillExtent, Fillers,
    FrozenDictionary, KeyedFillItem, KindBits, Missing, NamedRequest, NodeId, Offset, Position,
    Relation, RenderOutcome, RenderRequest, ReportText, Rows, Symbol, SyntaxCompleteness,
    TableFill, TextCarriage, TokenLink, TokenLinkColumn, TokenLinkRow, WalkError, WalkVocabulary,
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

struct Links;

ryo_language::fills! {
    Links => TokenLink, walk(KeyedWalk) |file, _words, rows| {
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
    type File<'f> = KeyedFile;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(_: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
    }

    fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

    fn render(
        _: &mut Self::File<'_>,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary() -> WalkVocabulary {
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

fn main() {
    assert_eq!(
        <Links as KeyedFillItem>::KEYS,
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
    let mut words = ryo_symbols::intern::service::layer(&base);

    let mut whole = Kept::default();
    let fill = ConnectionService.filled_keyed::<Links>(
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
    let fill = ConnectionService.filled_keyed::<Links>(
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
