//! What every `embedded` adapter must pass.
use super::super::interface::EmbeddedOutboundPort;
use super::super::types::Markup;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types::ScriptStretches;
use crate::domain::syntax::types::Written;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;

/// What a row is given: the text of a file.
type Input = &'static str;
/// How many blocks it holds, and where the first starts.
type Value = (usize, usize);
/// An adapter refuses nothing: a file with no block has none.
type Failure = ();

/// The rows every embedded adapter answers alike: how many blocks a file holds and where the first starts.
const BLOCKS: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_empty_file_has_no_block"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value((0, 0)),
    },
    Case {
        name: CaseName("a_file_with_no_script_has_no_block"),
        word: Word::Succeeds,
        input: || "<template><p>hi</p></template>",
        expect: Expect::Value((0, 0)),
    },
    Case {
        name: CaseName("a_script_is_a_block_that_starts_after_its_tag"),
        word: Word::Succeeds,
        input: || "<script>a</script>",
        expect: Expect::Value((1, 8)),
    },
];

/// Whether the adapter claims a path with this ending: a row's input is a file name.
const CLAIMS: &[Case<Input, Recognition, Failure>] = &[Case {
    name: CaseName("a_typescript_file_is_not_claimed"),
    word: Word::Succeeds,
    input: || "main.js",
    expect: Expect::Value(Recognition::Declines),
}];

/// Run the contract over `adapter`, which claims files ending in `own`.
pub(crate) fn check(adapter: &impl EmbeddedOutboundPort, own: Input) {
    cases::run(BLOCKS, Word::Succeeds, |text| {
        let mut blocks = ScriptStretches::default();
        adapter.blocks(Markup(text), &mut blocks);
        Ok((
            blocks.0.len(),
            blocks.0.first().map_or(0, |block| usize::from(block.start)),
        ))
    });
    cases::run(CLAIMS, Word::Succeeds, |path| {
        Ok(adapter.claims(SourcePath::from(path)))
    });
    let name = format!("component{own}");
    assert_eq!(
        adapter.claims(SourcePath::from(name.as_str())),
        Recognition::Reads,
        "the adapter claims a file with its own ending"
    );
    let mut typed = ScriptStretches::default();
    adapter.blocks(Markup(r#"<script lang="ts">a</script>"#), &mut typed);
    assert_eq!(
        typed.0.first().map(|block| block.written),
        Some(Written::TypeScript),
        "a block marked `lang=\"ts\"` is read as typed"
    );
    let storage = typed.0.as_ptr();
    adapter.blocks(Markup("<script>next</script>"), &mut typed);
    assert_eq!(typed.0.len(), 1);
    assert_eq!(typed.0.as_ptr(), storage);
    let block = typed.0.first().expect("replacement script");
    assert_eq!(usize::from(block.start), 8);
    assert_eq!(usize::from(block.end), 12);
    assert_eq!(block.written, Written::Script);
    adapter.blocks(Markup(""), &mut typed);
    assert_eq!(typed.0, []);
    assert_eq!(typed.0.as_ptr(), storage);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
