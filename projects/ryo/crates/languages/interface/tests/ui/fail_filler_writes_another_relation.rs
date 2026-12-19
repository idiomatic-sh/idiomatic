//! filler_writes_another_relation: the compiler rejects this.
use instrumentation::Off;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::types::{Coverage, FileCompleteness, FillCompleteness};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::{Function, ScopeRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;
use ryo_table::table::types::{ByteSpan, Offset};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::KindBits;

fn write_row<R>(rows: &mut impl Rows<R>, row: R) {
    rows.write(row);
}

struct WrongWalk;

impl Fillers for WrongWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ();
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
        WalkVocabulary::default()
    }
}

struct WrongItem<I> {
    instruments: I,
}

ryo_language::fills! {
    WrongItem<I> => Function, file<'f>(<WrongWalk as ryo_language::connection::concepts::fillers::interface::FillersServicePort>::File<'f>) |_file, _words, rows| {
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
