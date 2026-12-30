//! Parity unit tests for Python `logical_line_end`.

use super::tokens;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::outbound::syntax_tree::adapters::ruff_tree::types::SourceText;
use ruff_python_ast::PySourceType;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_parser::ParseOptions;
use ruff_text_size::Ranged as _;
use ryo_language::Offset;

/// Straightforward reference implementation of Python logical line-end resolution.
fn reference_logical_line_end(tokens: &[RuffToken], source: &str, offset: Offset) -> Offset {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut pos = usize::try_from(u32::from(offset)).unwrap_or(len).min(len);
    let mut tok_idx = tokens.partition_point(|tok| tok.end().to_usize() <= pos);
    loop {
        let mut line_end = pos;
        while bytes
            .get(line_end)
            .is_some_and(|&byte| byte != b'\n' && byte != b'\r')
        {
            line_end += 1_usize;
        }
        let mut extended = line_end;
        let mut fdepth = 0_usize;
        let mut tdepth = 0_usize;
        let mut scan = tok_idx;
        while let Some(tok) = tokens.get(scan) {
            if tok.start().to_usize() > extended && fdepth == 0_usize && tdepth == 0_usize {
                break;
            }
            let te = tok.end().to_usize();
            let kind = tok.kind();
            if kind == TokenKind::FStringStart {
                fdepth += 1_usize;
            } else if kind == TokenKind::FStringEnd {
                extended = extended.max(te);
                fdepth = fdepth.saturating_sub(1_usize);
            } else if kind == TokenKind::TStringStart {
                tdepth += 1_usize;
            } else if kind == TokenKind::TStringEnd {
                extended = extended.max(te);
                tdepth = tdepth.saturating_sub(1_usize);
            } else if kind == TokenKind::String || fdepth > 0_usize || tdepth > 0_usize {
                extended = extended.max(te);
            } else {
                // Non-string token outside interpolated strings.
            }
            scan += 1_usize;
        }
        if extended > line_end {
            tok_idx = scan;
            pos = extended;
            continue;
        }
        let mut trim = line_end;
        while trim > pos
            && bytes
                .get(trim - 1_usize)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        {
            trim -= 1_usize;
        }
        if trim > pos && bytes.get(trim - 1_usize) == Some(&b'\\') && line_end < len {
            let next = if bytes.get(line_end) == Some(&b'\r')
                && bytes.get(line_end + 1_usize) == Some(&b'\n')
            {
                line_end + 2_usize
            } else {
                line_end + 1_usize
            };
            if next > pos && next <= len {
                pos = next;
                while tokens
                    .get(tok_idx)
                    .is_some_and(|tok| tok.end().to_usize() <= pos)
                {
                    tok_idx += 1_usize;
                }
                continue;
            }
        }
        return Offset::from(u32::try_from(line_end).unwrap_or(u32::MAX));
    }
}

const CASES: &[Case<(), (), ()>] = &[Case {
    name: CaseName("logical_line_end_matches_reference_at_every_offset"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];

fn subject((): ()) -> Result<(), ()> {
    let samples = [
        "x = 1\ny = 2\n",
        "s = \"\"\"line 1\n\nline 3\"\"\"  # tag\nz = 0\n",
        "s = f\"\"\"hello\n{x}\nworld\"\"\"  # tag\n",
        "s = f\"{(\n    x + 1\n)}\"  # tag\n",
        "s = f\"{'''multi\nline'''}\nnext\"\n",
        "a = 1 + \\\n    2 + \\  \r\n    3\nb = 4",
        "x = (\n    1,\n    2,\n)\n",
        "# comment \\\ny = 1\n",
        "",
    ];
    for sample in samples {
        let parsed =
            ruff_python_parser::parse_unchecked(sample, ParseOptions::from(PySourceType::Python));
        let tok_slice = parsed.tokens();
        for pos in 0_usize..=sample.len() {
            let offset = Offset::from(u32::try_from(pos).unwrap_or(u32::MAX));
            let actual = tokens::logical_line_end(tok_slice, SourceText(sample), offset);
            let expected = reference_logical_line_end(tok_slice, sample, offset);
            assert_eq!(
                actual, expected,
                "logical_line_end mismatch at offset {pos} in sample {sample:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
