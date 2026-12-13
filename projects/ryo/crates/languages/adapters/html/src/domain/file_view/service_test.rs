//! Unit tests for the `file_view` domain service.

use super::interface::FileView as _;
use super::service::FileViewService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::relations::collections::relations::comment::item::CommentItem;
use crate::domain::relations::collections::relations::fixtures::contract::check;
use crate::domain::syntax::types::{Kind, Property};
use crate::fixtures::contracts::syntax;
use crate::fixtures::reading::reading;
use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{Count, FrozenDictionary, Lookup as _, NameText, Position, SourcePath, TextId};

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Walks a minimal HTML snippet and verifies `elements`, `kind`, and `property`.
    WalkAndRead,
    /// Interns text via `word` and confirms round-trip lookup in the dictionary.
    InternWord,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Unused failure type for infallible cases.
type Failure = ();

/// Case table for `file_view`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("walks_html_and_reads_elements_and_properties"),
        word: Word::Succeeds,
        input: || Scenario::WalkAndRead,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("interns_word_into_file_dictionary"),
        word: Word::Succeeds,
        input: || Scenario::InternWord,
        expect: Expect::Value("html"),
    },
];

/// Runs one `file_view` test scenario.
fn subject(scenario: Scenario) -> Value {
    let view = FileViewService::new(
        ryo_language::CellsService,
        crate::fixtures::contract::QuietKit,
        crate::domain::syntax::service::SyntaxService::new(crate::fixtures::contract::QuietKit),
    );
    match scenario {
        Scenario::WalkAndRead => {
            let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                crate::fixtures::contract::QuietKit,
            ));
            let mut writer = ryo_language::writer(&mut tree, Count::from(32_usize));
            let walked = syntax().read(
                SyntaxSource(b"<!-- hi --><p id=\"x\">ok</p>"),
                SourcePath::from("sample.html"),
                &mut writer,
            );
            assert_eq!(walked, Ok(()), "swc_html_parser walk must succeed");
            let finished = ryo_language::finished(&mut writer);
            let root = Position::from(0_u32);
            let root_ok = view.kind(finished, root) == Kind::Node(Node::SourceFile)
                && view.parent(finished, root) == root
                && view.elements(finished).count() > 0;
            let has_comment = view.elements(finished).any(|at| {
                view.kind(finished, at) == Kind::Node(Node::Comment)
                    && <&str>::from(view.property(finished, at, Property::Value)) == " hi "
            });
            let answer = reading::<CommentItem<crate::fixtures::contract::QuietKit>>("<!-- hi -->");
            check::<CommentItem<crate::fixtures::contract::QuietKit>>(&answer);
            if root_ok && has_comment {
                "ok"
            } else {
                "mismatch"
            }
        }
        Scenario::InternWord => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let sym = view.word(&mut words, NameText::from("html"));
            let frozen = ryo_language::share(&words);
            let raw = <&[u8]>::from(frozen.text(TextId::from(u32::from(sym))));
            if raw == b"html" { "html" } else { "mismatch" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
