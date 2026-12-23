//! Verify the syntax tree contract against the local adapter.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;

const CASES: &[Case<(), (), ()>] = &[Case {
    name: CaseName("the_oxc_parser_adapter_holds_the_syntax_tree_contract"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |()| {
        let adapter = super::factory::new(
            QuietKit,
            crate::domain::field_holding::factory::new(
                QuietKit,
                crate::domain::field_placing::factory::new(QuietKit),
            ),
            ryo_language::author::concepts::decoded::factory::new(QuietKit),
        );
        crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
        crate::outbound::syntax_tree::fixtures::contract::check_files(&adapter);
        Ok(())
    });
}
