//! Linear links over the completed native token prefix, never a second lexer.
use super::constants;
use super::interface::TokenLinksServicePort;
use super::types::{LinkKind, Opener, Pairing, TokenAt, TokenLink};
use crate::domain::tokens::types::Token;
use ryo_language::Position;

use ryo_language::NameText;

/// The `token_links` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct TokenLinksService<I> {
    /// Recorder shared by all scans on the worker.
    instruments: I,
}

impl<I: ryo_language::Instruments> TokenLinksService<I> {
    /// Bind the recorder once.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// The closing bracket of an opening one.
const fn closing(open: Token) -> Option<Token> {
    if matches!(open, Token::Lpar) {
        Some(Token::Rpar)
    } else if matches!(open, Token::Lsqb) {
        Some(Token::Rsqb)
    } else if matches!(open, Token::Lbrace) {
        Some(Token::Rbrace)
    } else {
        None
    }
}

impl<I: ryo_language::Instruments> TokenLinksServicePort for TokenLinksService<I> {
    fn link_kind(&self, kind: LinkKind) -> NameText<'static> {
        match kind {
            LinkKind::Next => NameText::from(constants::NEXT_TOKEN),
            LinkKind::Matching => NameText::from(constants::MATCHING_DELIMITER),
            LinkKind::Enclosing => NameText::from(constants::ENCLOSING_DELIMITER),
        }
    }

    fn scan<F>(
        &self,
        tokens: impl Iterator<Item = TokenAt>,
        stack: &mut Vec<Opener>,
        each: &mut F,
    ) -> Pairing
    where
        F: FnMut(TokenLink),
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TokenScanner.scan)
            )));
        stack.clear();
        let mut pairing = Pairing::Whole;
        let mut previous: Option<Position> = None;
        for TokenAt { id, token } in tokens {
            if token == Token::Errortoken {
                pairing = Pairing::Lost;
                previous = None;
                stack.clear();
                continue;
            }
            let mut paired = None;
            let mut enclosing = stack.last().map(|opener| opener.at);
            if closing(token).is_some() {
                stack.push(Opener { token, at: id });
            } else if matches!(token, Token::Rpar | Token::Rsqb | Token::Rbrace) {
                match stack.pop() {
                    Some(opener) if closing(opener.token) == Some(token) => {
                        paired = Some(opener.at);
                        enclosing = stack.last().map(|around| around.at);
                    }
                    Some(_) | None => {
                        pairing = Pairing::Lost;
                        stack.clear();
                        enclosing = None;
                    }
                }
            } else {
                // Any other token opens and closes nothing.
            }
            if let Some(source) = previous.replace(id) {
                each(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Next,
                });
            }
            if let Some(source) = paired {
                each(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Matching,
                });
            }
            if let Some(target) = enclosing {
                each(TokenLink {
                    source: id,
                    target,
                    kind: LinkKind::Enclosing,
                });
            }
        }
        if !stack.is_empty() {
            pairing = Pairing::Lost;
            stack.clear();
        }
        self.instruments.leave(mark, &[]);
        pairing
    }
}
