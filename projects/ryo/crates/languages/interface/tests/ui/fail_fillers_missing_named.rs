//! missing_named: the compiler rejects this.
use instrumentation::Off;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::types::{Coverage, FileCompleteness, FillCompleteness};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::Relation;
use ryo_relations::terms::types::AbsenceCause;
use ryo_tree::tree_read::types::KindBits;

struct MissingNamed;

impl Fillers for MissingNamed {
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

fn main() {}
