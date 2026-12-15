//! filler_writes_another_relation: the compiler rejects this.
use instrumentation::Off;
use ryo_language::{
    AbsenceCause, ByteSpan, Coverage, FileCompleteness, FileId, FileNotes, FillCompleteness,
    Fillers, Function, KindBits, NamedFills, NoSyntaxRenderer, NodeId, Offset, Relation, Rows,
    ScopeRow, SyntaxCompleteness, TableFill, TextCarriage, WalkVocabulary,
};

fn write_row<R>(rows: &mut impl Rows<R>, row: R) {
    rows.write(row);
}

struct WrongWalk;

impl Fillers for WrongWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments { &Off }
    type File<'f> = ();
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

struct WrongItem<I> { instruments: I }

ryo_language::fills! {
    WrongItem<I> => Function, file<'f>(<WrongWalk as ryo_language::Fillers>::File<'f>) |_file, _words, rows| {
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
