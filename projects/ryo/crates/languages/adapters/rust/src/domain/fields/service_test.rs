//! Unit tests for the `fields` domain service.

use super::interface::{FieldTree, Fields as _};
use super::service::FieldsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::labels::types::Field;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::Leaf;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::Position;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};

/// Scenarios exercising `FieldsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Verifies `names()` contains the `name` field and `field_of` assigns it to a `Fn`'s `Name`.
    FunctionNameField,
}

/// Case table for `fields`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("assigns_name_field_to_function_name_node"),
    word: Word::Succeeds,
    input: || Scenario::FunctionNameField,
    expect: Expect::Value("name,found"),
}];

/// Runs one `fields` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::FunctionNameField => {
            let piece =
                tree_of("fn f() {}").unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let labels = LabelsService::new(QuietKit);
            let grammar = crate::fixtures::kinds::GrammarProbe::default();
            let fields = FieldsService::new(labels.clone(), grammar.clone(), QuietKit);
            let has_name = ElementReadsService
                .positions(&elements)
                .any(|pos| fields.field_of(&tree, pos) == Field::Name);
            assert!(grammar.decoded.load(std::sync::atomic::Ordering::Relaxed) > 0);
            let label = <&str>::from(labels.field_name(Field::Name));
            let status = if has_name { "found" } else { "missing" };
            Box::leak(format!("{label},{status}").into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

impl FieldTree for Tree<'_> {
    fn parent(&self, at: Position) -> Position {
        crate::fixtures::contracts::reader().parent(self, at)
    }

    fn kind_bits(&self, at: Position) -> ryo_language::KindBits {
        ElementReadsService.kind_at(self.elements, at)
    }

    fn leaf(&self, at: Position) -> Leaf {
        crate::fixtures::contracts::reader().is_token(self, at)
    }

    fn children(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        ElementReadsService.children(self.elements, at)
    }
}
