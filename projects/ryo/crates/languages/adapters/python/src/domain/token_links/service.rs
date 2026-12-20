//! Linear links over the completed native token prefix, never a second lexer.
use super::constants;
use super::interface::TokenLinksServicePort;
use super::interface::TokenScanServicePort;
use super::types::{LinkKind, Opener, OpenerStack, Pairing, TokenAt, TokenLink};
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;

/// The `token_links` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct TokenLinksService<I, Out = ()> {
    /// Recorder shared by all scans on the worker.
    instruments: I,
    /// Destination borrowed by a bound projection.
    output: Out,
}

impl<I: Instruments> TokenLinksService<I> {
    /// Bind the recorder once.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            output: (),
        }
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

impl<I: Instruments> TokenLinksServicePort for TokenLinksService<I> {
    fn link_kind(&self, kind: LinkKind) -> NameText<'static> {
        match kind {
            LinkKind::Next => NameText::from(constants::NEXT_TOKEN),
            LinkKind::Matching => NameText::from(constants::MATCHING_DELIMITER),
            LinkKind::Enclosing => NameText::from(constants::ENCLOSING_DELIMITER),
        }
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Scan<'a, Out: FnMut(TokenLink) + 'a>
        = TokenLinksService<&'a I, &'a mut Out>
    where
        Self: 'a;
}
impl<'a, I: Instruments, Worker: TokenLinksServicePort<Recorder = I>, Out>
    From<(&'a Worker, &'a mut Out)> for TokenLinksService<&'a I, &'a mut Out>
{
    fn from((worker, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            instruments: worker.instruments(),
            output,
        }
    }
}

impl<I: Instruments, Out: FnMut(TokenLink)> TokenScanServicePort
    for TokenLinksService<&I, &mut Out>
{
    fn scan(&mut self, tokens: impl Iterator<Item = TokenAt>, stack: &mut OpenerStack) -> Pairing {
        let mark = self.instruments.enter(PointName::from(concat!(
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
                (self.output)(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Next,
                });
            }
            if let Some(source) = paired {
                (self.output)(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Matching,
                });
            }
            if let Some(target) = enclosing {
                (self.output)(TokenLink {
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
