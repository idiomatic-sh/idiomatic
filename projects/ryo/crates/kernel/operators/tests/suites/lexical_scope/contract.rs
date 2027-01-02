//! External contract tests for `lexical_scope` sessions.

use crate::composition;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_operators::lexical_scope;

#[test]
fn lexical_scope_service_resolves_nested_bindings() {
    let service = lexical_scope::factory::new(Off);
    let query = composition::prepare_lexical_scope_query(&service);
    assert_eq!(query(), Flag::Raised);
}
