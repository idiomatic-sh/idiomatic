//! The `walked_model` service's cases: section nesting, scopes, and definitions over walked files.

use super::super::interface::WalkedModel as _;
use super::WalkedModelService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{Decodings, MarkdownSyntax, WalkBuffers};
use crate::domain::file_view::types::{MarkdownFile, Modelled};
use crate::domain::model::types::{Scoped, Sections};
use crate::domain::model::{interface::Model as _, service::ModelService};
use crate::fixtures::contracts::{parser, view};
use crate::outbound::syntax::interface::SyntaxPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{ByteSlice, Count, FileId, FileTree, Position, SourcePath, finished, writer};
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
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    let mut walk = WalkBuffers::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        parser().read(
            SyntaxSource(text.as_bytes()),
            &mut decodings,
            &mut walk,
            &mut builder,
        );
        let _: &FileTree<crate::fixtures::contract::QuietKit> = finished(&mut builder);
    }
    let syntax = MarkdownSyntax {
        table: &tree,
        text: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let mut sections = Sections::default();
    let kit = CountedKit::default();
    let reader = WalkedModelService::new(kit.clone(), view());
    let mut file = MarkdownFile {
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        sections: &mut sections,
        text: &mut crate::domain::file_view::types::RowText::default(),
        target_joined: &mut crate::domain::file_view::types::JoinedTarget::default(),
        target_parts: &mut Vec::new(),
    };
    assert_eq!(kit.0.load(std::sync::atomic::Ordering::Relaxed), 0);
    let _first = reader.sectioned(&mut file);
    assert_eq!(kit.0.load(std::sync::atomic::Ordering::Relaxed), 1);
    let _again = reader.sectioned(&mut file);
    assert_eq!(kit.0.load(std::sync::atomic::Ordering::Relaxed), 1);
    let mut root_scope = "absent";
    ModelService::new(crate::fixtures::contract::QuietKit).visit_scopes(
        &sections,
        &[Position::from(0_u32)],
        &[],
        |_, scope| {
            root_scope = match scope {
                Scoped::Document => "doc",
                Scoped::Section(_) => "sec",
                Scoped::Nothing => "none",
            }
        },
    );
    let summary: Vec<String> = sections
        .0
        .iter()
        .map(|sec| format!("{}:{}", sec.level.0, u32::from(sec.end)))
        .collect();
    Cow::Owned(format!("root:{root_scope}|{}", summary.join(",")))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |text| Ok(subject(text)));
}

/// Counts section computations across repeated requests for one file.
#[derive(Clone, Default)]
struct CountedKit(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl ryo_language::Instruments for CountedKit {
    type Start = ();

    fn enter(&self, point: ryo_language::PointName) {
        assert_eq!(
            point,
            ryo_language::PointName::from(
                "ryo_markdown::domain::walked_model::service::WalkedModelService.settle"
            )
        );
        assert_eq!(self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed), 0);
    }

    fn leave(&self, (): Self::Start, _counts: &[ryo_language::MeasurementCount]) {}

    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}
