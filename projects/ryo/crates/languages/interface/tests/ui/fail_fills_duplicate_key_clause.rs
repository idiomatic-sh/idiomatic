//! fills_duplicate_key_clause: the compiler rejects this.
use instrumentation::Off;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::types::{Coverage, FileCompleteness, FillCompleteness};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::{TokenLink, TokenLinkColumn};
use ryo_relations::catalog::types::{Column, Relation};
use ryo_relations::terms::types::AbsenceCause;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::KindBits;

struct DuplicateKeyWalk;

impl Fillers for DuplicateKeyWalk {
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

struct DuplicateKeyItem<I> {
    instruments: I,
}

ryo_language::fills! {
    DuplicateKeyItem<I> => TokenLink, file<'f>(<DuplicateKeyWalk as ryo_language::connection::concepts::fillers::interface::FillersServicePort>::File<'f>) |_file, _words, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
}

fn main() {}
