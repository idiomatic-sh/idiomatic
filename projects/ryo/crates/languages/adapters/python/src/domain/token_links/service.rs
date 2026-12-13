//! Linear links over the completed native token prefix, never a second lexer.

/// Stable replay identifier retained when the scanner moved into the service.
const POINT_SCAN: &str = concat!(
    module_path!(),
    stringify!(::),
    stringify!(TokenScanner.scan)
);

use super::constants;
use super::interface::TokenLinks;
use super::types::{LinkKind, Opener, Pairing, TokenAt, TokenLink};
use crate::domain::node_projection::types::RowProjection;
use crate::domain::tokens::types::Token;
use ryo_language::Position;

use ryo_language::NameText;

use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::interface::NodeRows;
use crate::domain::node_projection::types::SyntaxFile;

/// Scan tokens and project links using the worker's row policies.
#[derive(Debug)]
pub(crate) struct TokenLinksService<I, N, W> {
    /// Row policies selected at the provider root.
    projection: RowProjection<N, W>,
    /// Measuring kit for this provider.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W> TokenLinksService<I, N, W> {
    /// Bind the worker and row projections for both demand modes.
    pub(crate) const fn new(projection: RowProjection<N, W>, instruments: I) -> Self {
        Self {
            projection,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows, W: ModelNames> TokenLinks
    for TokenLinksService<I, N, W>
{
    /// One row of the relation: a link between two tokens, its kind written by its handle.
    fn link_row(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        link: TokenLink,
    ) -> ryo_language::TokenLinkRow {
        ryo_language::TokenLinkRow {
            source: self.projection.nodes.node_cell(syntax, link.source),
            target: self.projection.nodes.node_cell(syntax, link.target),
            link_kind: self
                .projection
                .names
                .fixed_word(words, memo, self.link_kind(link.kind)),
            file: syntax.file,
            span: self.projection.nodes.span_at(syntax, link.source),
        }
    }

    fn link_kind(&self, kind: LinkKind) -> NameText<'static> {
        match kind {
            LinkKind::Next => NameText::from(constants::NEXT_TOKEN),
            LinkKind::Matching => NameText::from(constants::MATCHING_DELIMITER),
            LinkKind::Enclosing => NameText::from(constants::ENCLOSING_DELIMITER),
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

impl<I: ryo_language::Instruments, N, W> super::interface::ScanLinks
    for TokenLinksService<I, N, W>
{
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
            .enter(ryo_language::PointName::from(POINT_SCAN));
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
