//! filler_writes_another_relation: the compiler rejects this.

use ryo_language::{
    AbsenceCause, ByteSlice, ByteSpan, Bytes, Coverage, Dictionary, FileCompleteness, FileId,
    FileRows, FillCompleteness, Fillers, Function, KindBits, NamedRequest, NodeId, Offset,
    Relation, RenderOutcome, RenderRequest, Rows, ScopeRow, SyntaxCompleteness, TableFill,
    TextCarriage, WalkError, WalkVocabulary,
};

fn write_row<R>(rows: &mut impl Rows<R>, row: R) {
    rows.write(row);
}

struct WrongWalk;

impl Fillers for WrongWalk {
    type File<'f> = ();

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

    fn notes(_: &mut Self::File<'_>, _: &ryo_language::FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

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

struct WrongItem;

ryo_language::fills! {
    WrongItem => Function, walk(WrongWalk) |_file, _words, rows| {
        write_row(
            rows,
            ScopeRow {
                child: NodeId::from(0_u64),
                parent: NodeId::from(0_u64),
                file: FileId::from(0_u32),
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            },
        );
    }
}

fn main() {}
