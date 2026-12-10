//! The writer of the adapter, its tree-sink trait, and pure parser helpers.

pub(super) mod service;

use super::constants::{IMPORT, RULE_BODIES, URL};
use super::types::{
    Body, ByteIndex, Contents, CssText, Recovered, RecoveryList, TargetMatch, TargetScratch,
};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::service::mirror;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use crate::domain::walked_targets::service::WalkedTargetsService;
use cssparser::{Delimiter, ParseError, Parser, Token};
use ryo_language::{NameText, Offset, SourcePath};

/// A tree the writer writes the library's callbacks and tokens into.
pub(super) trait Out {
    /// Opens a node of `kind` at `at`.
    fn enter(&mut self, kind: Kind, at: Offset);
    /// Closes the innermost node at `at`.
    fn leave(&mut self, at: Offset);
    /// Writes a token of `kind` over `from..to`, with the text the library decoded from it when it is given.
    fn token(&mut self, kind: Kind, from: Offset, to: Offset, decoded: Option<NameText<'_>>);
    /// Records what is said of the file at `from..to`.
    fn diagnose(&mut self, message: NameText<'_>, from: Offset, to: Offset);
}

/// Where the parser is, in bytes from the start of its text.
pub(super) fn place(input: &Parser<'_>) -> ByteIndex {
    ByteIndex(input.position().byte_index())
}

/// Whether the value `input` holds has a `{}` block at its top beside other content.
pub(super) fn contents(input: &mut Parser<'_>) -> Contents {
    let mut block = false;
    let mut content = 0_usize;
    while let Ok(token) = input.next() {
        block |= matches!(token, Token::CurlyBracketBlock);
        content += 1;
    }
    if block && content > 1 {
        Contents::HoldsBlock
    } else {
        Contents::Plain
    }
}

/// What the body of the at-rule `name` holds: rules for an at-rule CSS defines so, with or without a vendor prefix (`-webkit-`).
pub(super) fn body_of(name: NameText<'_>) -> Body {
    let raw: &str = name.into();
    let unprefixed = raw
        .strip_prefix('-')
        .and_then(|rest| rest.split_once('-'))
        .map_or(raw, |(_, rest)| rest);
    if RULE_BODIES
        .iter()
        .any(|each| each.eq_ignore_ascii_case(unprefixed))
    {
        Body::Rules
    } else {
        Body::Components
    }
}

/// Resolves the target the token `parser` has just read against `location` into `scratch.resolved_text`,
/// returning `TargetMatch::Found` when the token names a target. The parser is set back where it was.
pub(super) fn target(
    parser: &mut Parser<'_>,
    token: &Token<'_>,
    location: SourcePath<'_>,
    scratch: &mut TargetScratch<'_>,
) -> TargetMatch {
    if let Token::UnquotedUrl(url) = token {
        WalkedTargetsService.resolve_target_into(
            location,
            NameText::from(url.as_ref()),
            scratch.resolved_text,
            scratch.joined_text,
            scratch.path_parts,
        );
        return TargetMatch::Found;
    }
    if let Token::Function(name) = token
        && name.eq_ignore_ascii_case(URL)
    {
        let state = parser.state();
        scratch.url_text.0.clear();
        let found = parser.parse_nested_block(|inner| {
            let text = inner.expect_string()?;
            scratch.url_text.0.push_str(text.as_ref());
            Ok::<_, ParseError<()>>(())
        });
        parser.reset(&state);
        if found.is_err() {
            return TargetMatch::None;
        }
        WalkedTargetsService.resolve_target_into(
            location,
            NameText::from(scratch.url_text.0.as_str()),
            scratch.resolved_text,
            scratch.joined_text,
            scratch.path_parts,
        );
        return TargetMatch::Found;
    }
    if let Token::AtKeyword(name) = token
        && name.eq_ignore_ascii_case(IMPORT)
    {
        let state = parser.state();
        scratch.url_text.0.clear();
        let found = parser.expect_url_or_string().map(|url| {
            scratch.url_text.0.push_str(url.as_ref());
        });
        parser.reset(&state);
        if found.is_err() {
            return TargetMatch::None;
        }
        WalkedTargetsService.resolve_target_into(
            location,
            NameText::from(scratch.url_text.0.as_str()),
            scratch.resolved_text,
            scratch.joined_text,
            scratch.path_parts,
        );
        return TargetMatch::Found;
    }
    TargetMatch::None
}

/// The kind of the token that closes the block `token` opens: its mirror; nothing for a token that opens none.
pub(super) const fn closer(token: Kind) -> Option<Kind> {
    match token {
        Kind::Token(lexeme) => match mirror(lexeme) {
            Some(closed) => Some(Kind::Token(closed)),
            None => None,
        },
        Kind::Node(_) | Kind::Extra(_) => None,
    }
}

/// Advances `scan` past leading whitespace, comments, CDO (`<!--`), and CDC (`-->`).
fn skip_sheet_trivia(scan: &mut Parser<'_>) {
    loop {
        let state = scan.state();
        if !matches!(
            scan.next_including_whitespace_and_comments(),
            Ok(Token::WhiteSpace(..) | Token::Comment(..) | Token::CDO | Token::CDC)
        ) {
            scan.reset(&state);
            return;
        }
    }
}

/// Locates the exact start offset of a recovered `slice` within `text[before..after]` without pointer arithmetic.
pub(super) fn recovered_start(
    text: CssText<'_>,
    before: ByteIndex,
    after: ByteIndex,
    slice: Recovered<'_>,
    list: RecoveryList,
) -> ByteIndex {
    let window = text.0.get(before.0..after.0).unwrap_or_default();
    let mut scan = Parser::new(window);
    match list {
        RecoveryList::RuleBody => loop {
            scan.skip_whitespace();
            let pos = place(&scan);
            match scan.next_including_whitespace_and_comments() {
                Ok(
                    Token::CloseCurlyBracket
                    | Token::WhiteSpace(..)
                    | Token::Semicolon
                    | Token::Comment(..),
                ) => {}
                Ok(_) | Err(_) => return ByteIndex(before.0 + pos.0),
            }
        },
        RecoveryList::Stylesheet => {
            skip_sheet_trivia(&mut scan);
            let pos = place(&scan);
            if window
                .get(pos.0..)
                .is_some_and(|rest| rest.starts_with(slice.0))
            {
                return ByteIndex(before.0 + pos.0);
            }
            let delimiters = Delimiter::Semicolon | Delimiter::CurlyBracketBlock;
            match scan.parse_until_after(delimiters, |_| Ok::<(), ParseError<()>>(())) {
                Ok(()) | Err(_) => {}
            }
            skip_sheet_trivia(&mut scan);
            ByteIndex(before.0 + place(&scan).0)
        }
    }
}
