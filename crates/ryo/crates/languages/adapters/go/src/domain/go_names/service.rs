//! Implementation of `Names`.

use super::constants::{BLANK, DOT};
use super::interface::GoNames;
use super::types::{Blankness, Callee, Dottedness, NameAdjacency, Placement, Unresolved};
use crate::domain::constraints::interface::Constraints as _;
use crate::domain::constraints::service::ConstraintsService;
use crate::domain::constraints::types::ConstraintBytes;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DottedBuffer, WalkWords, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{
    child, children, decoded_at, end_at, first_token_text, is_token, kind, nodes, parent, start_at,
    token, word, written,
};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::constants::{BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, LINE_COMMENT};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Flag, NO_SYMBOL, NameText, Position, Symbol, SymbolTable as _, SymbolTableService,
    Symbols, Terms as _, TermsService, UnknownReason,
};

/// Stateless service implementing `GoNames`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GoNamesService;

/// The node an expression is a selection or an instantiation of: its operand.
fn operand(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    nodes(tree, at).next()
}

/// The identifier a selection selects: its last node.
fn selected(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    nodes(tree, at)
        .last()
        .filter(|each| kind(tree, *each) == Kind::Node(Node::Ident))
}

/// The first token among the children of the element at `of`.
fn first_token(tree: &WalkedTree<'_>, of: Position) -> Option<Position> {
    children(tree, of).find(|each| is_token(tree, *each) == Leaf::Token)
}

/// Adds the dotted name the expression at `at` writes to the reusable buffer.
fn push_dotted(tree: &WalkedTree<'_>, name: &mut DottedBuffer, at: Position) {
    match kind(tree, at) {
        Kind::Node(Node::Ident) => {
            if let Some(tok) = first_token(tree, at) {
                name.0.push_str(written(tree, tok).0);
            }
        }
        Kind::Node(Node::SelectorExpr) => {
            if let Some(value) = operand(tree, at) {
                push_dotted(tree, name, value);
            }
            name.0.push_str(DOT);
            if let Some(selection) = selected(tree, at) {
                push_dotted(tree, name, selection);
            }
        }
        Kind::Node(Node::IndexListExpr) => {
            if let Some(value) = operand(tree, at) {
                push_dotted(tree, name, value);
            }
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => {}
    }
}

/// The base of a type: a pointer, a parenthesized type and the type arguments of a generic one are stripped.
fn base(tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
    let mut at = at;
    while matches!(
        kind(tree, at),
        Kind::Node(Node::StarExpr | Node::ParenExpr | Node::IndexExpr | Node::IndexListExpr)
    ) {
        at = nodes(tree, at).next()?;
    }
    Some(at)
}

/// Whether nothing but blank space is written before the element at `at` on its line.
fn placement(tree: &WalkedTree<'_>, at: Position) -> Placement {
    let start = usize::try_from(u32::from(start_at(tree, at))).unwrap_or(usize::MAX);
    let source = <&[u8]>::from(tree.source);
    let before = source.get(..start).unwrap_or_default();
    let line = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(before, |newline| {
            before.get(newline + 1..).unwrap_or_default()
        });
    if line.iter().all(u8::is_ascii_whitespace) {
        Placement::LineStart
    } else {
        Placement::AfterCode
    }
}

/// Whether `next` starts on the line after the one `last` ends on, with only blank space between them.
fn adjacency(tree: &WalkedTree<'_>, last: Position, next: Position) -> NameAdjacency {
    let from = usize::try_from(u32::from(end_at(tree, last))).unwrap_or(usize::MAX);
    let to = usize::try_from(u32::from(start_at(tree, next))).unwrap_or(usize::MAX);
    let source = <&[u8]>::from(tree.source);
    let gap = source.get(from..to).unwrap_or_default();
    if gap.iter().all(u8::is_ascii_whitespace) && gap.split(|byte| *byte == b'\n').count() == 2 {
        NameAdjacency::NextLine
    } else {
        NameAdjacency::Apart
    }
}

impl GoNames for GoNamesService {
    fn named_symbol(&self, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
        SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), text)
    }

    fn unknown(&self, reason: Unresolved) -> Symbol {
        let code = match reason {
            Unresolved::DynamicCallee => 32_u8,
            Unresolved::DeclaredByPackage => 33_u8,
            Unresolved::DotImport => 34_u8,
            Unresolved::NotText => 35_u8,
            Unresolved::Unnamed => 36_u8,
            Unresolved::AmbiguousKey => 37_u8,
        };
        TermsService.unknown_symbol(UnknownReason::from(code))
    }

    fn dottedness(&self, tree: &WalkedTree<'_>, at: Position) -> Dottedness {
        let mut at = at;
        loop {
            match kind(tree, at) {
                Kind::Node(Node::Ident) => return Dottedness::Dotted,
                Kind::Node(Node::SelectorExpr) if selected(tree, at).is_some() => {
                    match operand(tree, at) {
                        Some(value) => at = value,
                        None => return Dottedness::Other,
                    }
                }
                Kind::Node(Node::IndexListExpr) => match operand(tree, at) {
                    Some(value) => at = value,
                    None => return Dottedness::Other,
                },
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Dottedness::Other,
            }
        }
    }

    fn dotted(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Option<Symbol> {
        if self.dottedness(tree, at) == Dottedness::Other {
            return None;
        }
        if kind(tree, at) == Kind::Node(Node::Ident) {
            return first_token_text(tree, symbols, at);
        }
        let mut name = symbols.dotted.borrow_mut();
        name.0.clear();
        push_dotted(tree, &mut name, at);
        Some(word(symbols, NameText::from(name.0.as_str())))
    }

    fn string_token(&self, tree: &WalkedTree<'_>, at: Position) -> Option<Position> {
        child(tree, at, Kind::Token(Token::String))
    }

    fn string_or_unknown(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        self.string_token(tree, at)
            .and_then(|tok| decoded_at(tree, tok))
            .map_or_else(
                || self.unknown(Unresolved::NotText),
                |decoded| word(symbols, NameText::from(decoded.0.as_ref())),
            )
    }

    fn specifier(&self, tree: &WalkedTree<'_>, at: Position) -> Flag {
        if kind(tree, parent(tree, at)) == Kind::Node(Node::ImportSpec) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn import_binding(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        let mut written_nodes = nodes(tree, at);
        let (first, second) = (written_nodes.next(), written_nodes.next());
        match (first, second) {
            (Some(alias), Some(_)) => {
                if child(tree, alias, Kind::Token(Token::Period)).is_some() {
                    self.unknown(Unresolved::DotImport)
                } else {
                    first_token_text(tree, symbols, alias)
                        .unwrap_or_else(|| self.unknown(Unresolved::DeclaredByPackage))
                }
            }
            _ => self.unknown(Unresolved::DeclaredByPackage),
        }
    }

    fn import_target(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let path = nodes(tree, at).last()?;
        Some(self.string_or_unknown(tree, symbols, path))
    }

    fn name_of(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        ident: Position,
    ) -> Option<Symbol> {
        (kind(tree, ident) == Kind::Node(Node::Ident))
            .then(|| first_token_text(tree, symbols, ident))
            .flatten()
    }

    fn blankness(&self, tree: &WalkedTree<'_>, ident: Position) -> Blankness {
        if written(tree, ident).0 == BLANK {
            Blankness::Blank
        } else {
            Blankness::Named
        }
    }

    fn embedded_name(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let at = base(tree, at)?;
        if kind(tree, at) == Kind::Node(Node::SelectorExpr) {
            let each = nodes(tree, at).last()?;
            self.name_of(tree, symbols, each)
        } else {
            self.name_of(tree, symbols, at)
        }
    }

    fn base_of(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Option<Symbol> {
        let at = base(tree, at)?;
        self.dotted(tree, symbols, at)
    }

    fn callee_of(&self, tree: &WalkedTree<'_>, callee: Position) -> Callee {
        if matches!(
            kind(tree, callee),
            Kind::Node(
                Node::ArrayType
                    | Node::MapType
                    | Node::ChanType
                    | Node::FuncType
                    | Node::StructType
                    | Node::InterfaceType,
            )
        ) {
            Callee::Conversion
        } else if self.dottedness(tree, callee) == Dottedness::Dotted {
            Callee::Named
        } else {
            Callee::Dynamic
        }
    }

    fn comment_text(&self, tree: &WalkedTree<'_>, symbols: &WalkWords<'_>, at: Position) -> Symbol {
        let text = written(tree, at).0;
        let inner = text.strip_prefix(LINE_COMMENT).unwrap_or_else(|| {
            text.strip_prefix(BLOCK_COMMENT_OPEN).map_or(text, |rest| {
                rest.strip_suffix(BLOCK_COMMENT_CLOSE).unwrap_or(rest)
            })
        });
        word(symbols, NameText::from(inner))
    }

    fn documentation(&self, tree: &WalkedTree<'_>, at: Position) -> Flag {
        if placement(tree, at) == Placement::AfterCode {
            return Flag::Lowered;
        }
        let mut last = at;
        for next in children(tree, parent(tree, at))
            .skip_while(|each| *each != at)
            .skip(1)
        {
            if kind(tree, next) == Kind::Extra(Extra::Whitespace) {
                continue;
            }
            if adjacency(tree, last, next) == NameAdjacency::Apart {
                return Flag::Lowered;
            }
            match kind(tree, next) {
                Kind::Token(Token::Comment) => last = next,
                Kind::Node(
                    Node::FuncDecl
                    | Node::GenDecl
                    | Node::TypeSpec
                    | Node::ValueSpec
                    | Node::ImportSpec
                    | Node::Field,
                )
                | Kind::Token(Token::Package) => return Flag::Raised,
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return Flag::Lowered,
            }
        }
        Flag::Lowered
    }

    fn directive_kind(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        let line = ConstraintBytes(written(tree, at).0.as_bytes());
        let kind_bytes = ConstraintsService
            .kind_of(ConstraintsService.written(line))
            .0;
        let kind_str = std::str::from_utf8(kind_bytes).unwrap_or_default();
        word(symbols, NameText::from(kind_str))
    }

    fn directive_text(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
    ) -> Symbol {
        let line = ConstraintBytes(written(tree, at).0.as_bytes());
        let expression =
            std::str::from_utf8(ConstraintsService.argument(line).0).unwrap_or_default();
        word(symbols, NameText::from(expression))
    }

    fn named(&self, symbols: &WalkWords<'_>, text: NameText<'_>) -> Symbol {
        word(symbols, text)
    }

    fn arguments_of<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        nodes(tree, call).skip(1)
    }

    fn passed(&self, tree: &WalkedTree<'_>, symbols: &WalkWords<'_>, argument: Position) -> Symbol {
        let mut current = argument;
        loop {
            match kind(tree, current) {
                Kind::Node(Node::Ident) => {
                    return self.name_of(tree, symbols, current).unwrap_or(NO_SYMBOL);
                }
                Kind::Node(Node::ParenExpr | Node::StarExpr) => {}
                Kind::Node(Node::UnaryExpr) if token(tree, current, Token::And).is_some() => {}
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return NO_SYMBOL,
            }
            match nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return NO_SYMBOL,
            }
        }
    }
}
