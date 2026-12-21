#![no_main]

use instrumentation::Off;
use libfuzzer_sys::fuzz_target;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::{program, program_line, program_text, query_syntax, query_tokens, ryo_ql_syntax};

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }

    let Ok(text) = str::from_utf8(data) else {
        return;
    };
    let tokens = || query_tokens::factory::new(Off);
    let expressions = query_syntax::factory::new(tokens(), Off);
    let lines = program_line::factory::new(expressions, tokens(), Off);
    let grammar = program_text::factory::new(lines, program::factory::new(Off), Off);
    drop(ryo_ql_syntax::factory::new(grammar, Off).read(text.into()));
});
