//! Rust implementation headers and the shared index of unambiguous local type names.
use super::constants::{DECLARATIONS, OMITTED};
use super::interface::ImplementationsServicePort;
use super::types::Header;
use super::types::ImplHeader;
use super::types::Opening;
use super::types::UniqueDeclaration;
use crate::domain::file_view::types::RustTree;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort as Names;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;
use crate::domain::spelling::types::{DeclarationState, TypeDeclaration};
use crate::domain::syntax::types::Gap;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Leaf;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::{ByteSpan, Position};
use ryo_language::{CountName, MeasurementCount};
/// Rust implementations and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ImplementationsService<I, E, A, N> {
    /// Worker recorder.
    instruments: I,
    /// Typed syntax element reader.
    elements: E,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Derived name policy.
    names: N,
}
impl<I: Instruments, E: Columns, A: NavigationServicePort, N: Names>
    ImplementationsService<I, E, A, N>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(instruments: I, elements: E, navigation: A, names: N) -> Self {
        Self {
            instruments,
            elements,
            navigation,
            names,
        }
    }
    /// Read both sides of a trait implementation header.
    fn header(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
        opened: &mut Opening,
        gap: &mut Gap,
    ) {
        for each in Columns::children(&self.elements, tree.elements, at) {
            let element = self.navigation.kind(tree, each);
            if element == Kind::Node(Node::AssocItemList) {
                *opened = Opening::Body;
                return;
            }
            if *opened == Opening::Body {
                return;
            }
            if OMITTED.contains(&element) {
                continue;
            }
            if self.navigation.is_token(tree, each) == Leaf::Node {
                self.header(tree, symbols, each, opened, gap);
                continue;
            }
            if *opened == Opening::Before {
                if element == Kind::Token(Token::ImplKw) {
                    *opened = Opening::Header;
                }
                continue;
            }
            self.navigation.push_token(tree, symbols, each, gap);
        }
    }
}
impl<I: Instruments, E: Columns, A: NavigationServicePort, N: Names> ImplementationsServicePort
    for ImplementationsService<I, E, A, N>
{
    fn implemented(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        at: Position,
    ) -> ImplHeader {
        let begun = Names::begin_name(&self.names, symbols);
        let mut gap = Gap::Start;
        self.header(tree, symbols, at, &mut Opening::Before, &mut gap);
        let name = Names::end_name(&self.names, symbols, begun);
        if gap == Gap::Start {
            return ImplHeader::Absent;
        }
        let FoundPosition::Found(keyword) =
            self.navigation.child(tree, at, Kind::Token(Token::ImplKw))
        else {
            return ImplHeader::Absent;
        };
        let to = match self
            .navigation
            .child(tree, at, Kind::Node(Node::AssocItemList))
        {
            FoundPosition::Found(body) => self.navigation.start(tree, body),
            FoundPosition::Absent => self.navigation.end(tree, at),
        };
        ImplHeader::Found(Header {
            name,
            from: self.navigation.start(tree, keyword),
            to,
        })
    }
    fn declared_once(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        name: RustSpelling,
    ) -> UniqueDeclaration {
        let bytes = <&[u8]>::from(tree.source);
        let key = |span: ByteSpan| {
            let Ok(start) = usize::try_from(u32::from(span.start)) else {
                return None;
            };
            let Ok(end) = usize::try_from(u32::from(span.end)) else {
                return None;
            };
            bytes.get(start..end)
        };
        if symbols.indexed == DeclarationState::Unbuilt {
            let mark = self.instruments.enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImplementationNames.index)
            )));

            for at in Columns::positions(&self.elements, tree.elements) {
                if !matches!(
                    self.navigation.kind(tree, at),
                    Kind::Node(Node::Struct | Node::Enum)
                ) {
                    continue;
                }
                let Some(declared) =
                    Option::from(self.navigation.child(tree, at, Kind::Node(Node::Name)))
                        .and_then(|each| Option::from(self.navigation.name_text(tree, each)))
                else {
                    continue;
                };
                if let RustSpelling::Source(span) = declared {
                    symbols.declarations.push(TypeDeclaration { span, at });
                }
            }
            symbols
                .declarations
                .sort_unstable_by_key(|item| key(item.span));
            symbols.indexed = DeclarationState::Sorted;
            self.instruments.leave(
                mark,
                &[MeasurementCount {
                    name: CountName::from(DECLARATIONS),
                    value: u64::try_from(symbols.declarations.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                }],
            );
        }
        let SymbolText::Text(text) = self.names.text_of(symbols, tree.source, name) else {
            return UniqueDeclaration::Absent;
        };
        let wanted = Some(<&str>::from(text).as_bytes());
        let entries = &symbols.declarations;
        let first = entries.partition_point(|item| key(item.span) < wanted);
        match entries.get(first..) {
            Some([TypeDeclaration { span, at }, rest @ ..])
                if key(*span) == wanted
                    && rest.first().is_none_or(|item| key(item.span) != wanted) =>
            {
                UniqueDeclaration::Unique(*at)
            }
            _ => UniqueDeclaration::Absent,
        }
    }
}
