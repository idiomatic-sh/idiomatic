//! The `walked_model` service's cases: section nesting, scopes, and definitions over walked files.
use super::interface::WalkedModelServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{
    JoinedTarget, MarkdownFile, MarkdownScratch, MarkdownSyntax, Modelled, RowText, TextSlices,
};
use crate::domain::labels::types::Defined;
use crate::domain::model::interface::ModelServicePort as _;
use crate::domain::model::types::{HeadingScope, Holding, Scoped, Section, Sections, Up};
use crate::domain::syntax::types::Level;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_replay::PointProbe;
use std::borrow::Cow;

/// Markdown input text.
type Input = &'static str;
/// Summary of settled sections `(level, end)` joined by comma.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("nests_h2_inside_h1_and_closes_both_at_next_h1"),
        word: Word::Succeeds,
        input: || "# A\n## B\n# C\n",
        expect: Expect::Value(Cow::Borrowed("root:doc|1:9,2:9,1:13")),
    },
    Case {
        name: CaseName("document_without_headings_has_zero_sections"),
        word: Word::Succeeds,
        input: || "just text\n",
        expect: Expect::Value(Cow::Borrowed("root:doc|")),
    },
];

/// Walks `text` and summarizes its root scope and settled sections.
fn subject(text: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::walked_model::service::FileViews.settle"
    ));
    let service = super::factory::new(
        point.worker(),
        contracts::build_view(
            point.worker(),
            ryo_provider_fixtures::dictionaries(point.worker()),
        ),
    );
    let (tree, decodings) = contracts::parse(point.storage(), text.as_bytes());
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let mut sections = Sections::default();
    let mut file = MarkdownFile {
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        sections: &mut sections,
        text: &mut RowText::default(),
        target_joined: &mut JoinedTarget::default(),
        target_parts: &mut TextSlices::default(),
    };
    assert_eq!(file.modelled, Modelled::Waiting);
    point
        .verify_once(|| {
            let _first = service.sectioned(&mut file);
            assert_eq!(file.modelled, Modelled::Done);
            let _again = service.sectioned(&mut file);
        })
        .expect("repeated reads settle sections once on the worker");
    let mut root_scope = "absent";
    for HeadingScope { scope, .. } in crate::domain::model::factory::new(QuietKit).visit_scopes(
        &sections,
        &[Position::from(0_u32)],
        &[],
    ) {
        root_scope = match scope {
            Scoped::Document => "doc",
            Scoped::Section(_) => "sec",
            Scoped::Nothing => "none",
        };
    }
    let summary: Vec<String> = sections
        .0
        .iter()
        .map(|sec| format!("{}:{}", sec.level.0, u32::from(sec.end)))
        .collect();
    Cow::Owned(format!("root:{root_scope}|{}", summary.join(",")))
}

#[test]
fn succeeds() {
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Scope,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::walked_model::service::FileViews.settle"
            ),
            1,
            "scope/input.md",
            include_bytes!("../../../tests/fixtures/relations/scope/input.md")
        ),
        6
    );
    check(&super::factory::new(
        QuietKit,
        contracts::build_view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
    ));
    cases::run(CASES, Word::Succeeds, |text| Ok(subject(text)));
}

/// Check the heading owns the paragraph while the document owns the heading.
fn check(service: &impl WalkedModelServicePort<QuietKit>) {
    let source = b"# A\nbody\n";
    let (tree, decodings) = contracts::parse(QuietKit, source);
    let syntax = MarkdownSyntax {
        table: tree.as_ref(),
        text: ByteSlice::from(source.as_slice()),
        file: FileId::from(1_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let mut scratch = MarkdownScratch::default();
    let mut file = MarkdownFile {
        syntax,
        sections: &mut scratch.sections,
        modelled: Modelled::Waiting,
        text: &mut scratch.text,
        target_parts: &mut scratch.target_parts,
        target_joined: &mut scratch.target_joined,
        line_starts: &mut scratch.line_starts,
    };
    let heading = Position::from(2_u32);
    let section = Section {
        heading,
        parent: Position::from(0_u32),
        level: Level(1),
        end: Offset::from(9_u32),
        up: Up::Document,
    };
    let expected = Sections(vec![section]);
    assert_eq!(service.sectioned(&mut file).sections, &expected);
    let paragraph = Position::from(3_u32);
    assert_eq!(
        service.holding(&syntax, &expected, paragraph),
        Holding::Section(section)
    );
    assert_eq!(service.owner(&syntax, &expected, paragraph), heading);
    assert_eq!(
        service.owner(&syntax, &expected, heading),
        Position::from(0_u32)
    );
    assert_eq!(service.defined(&syntax, heading), Defined::Section);
}
