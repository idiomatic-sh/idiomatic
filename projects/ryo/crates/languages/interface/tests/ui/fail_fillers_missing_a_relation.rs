//! fillers_missing_a_relation: the compiler rejects this.

use ryo_language::{
    AbsenceCause, Coverage, FileCompleteness, FillCompleteness, Fillers, KindBits,
    SyntaxCompleteness, TextCarriage, WalkVocabulary,
};

macro_rules! all_but_function_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_function_entry!($module $row); )* )*
    };
}

struct Missing;

impl Fillers for Missing {
    type Instruments = instrumentation::Off;
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer { &ryo_language::NoSyntaxRenderer }

    ryo_language::each_relation!(all_but_function);

    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: ryo_language::Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

fn main() {}
