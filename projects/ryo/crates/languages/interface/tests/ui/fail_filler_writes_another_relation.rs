//! filler_writes_another_relation: the compiler rejects this.

use ryo_language::{
    AbsenceCause, ByteSpan, Coverage, FileCompleteness, FileId, FillCompleteness, Fillers,
    Function, KindBits, NodeId, Offset, Relation, Rows, ScopeRow, SyntaxCompleteness, TextCarriage,
    WalkVocabulary,
};

fn write_row<R>(rows: &mut impl Rows<R>, row: R) {
    rows.write(row);
}

struct WrongWalk;

impl Fillers for WrongWalk {
    type Instruments = instrumentation::Off;
    fn instruments(&self) -> &Self::Instruments { &instrumentation::Off }
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;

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

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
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
