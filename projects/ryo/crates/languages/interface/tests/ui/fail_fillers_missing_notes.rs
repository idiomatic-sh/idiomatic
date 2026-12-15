//! missing_notes: the compiler rejects this.
use instrumentation::Off;
use ryo_language::{
    AbsenceCause, Coverage, FileCompleteness, FillCompleteness, Fillers, KindBits, NamedFills,
    NoSyntaxRenderer, Relation, SyntaxCompleteness, TableFill, TextCarriage, WalkVocabulary,
};

struct MissingNotes;

impl Fillers for MissingNotes {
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

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

fn main() {}
