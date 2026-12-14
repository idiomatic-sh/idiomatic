//! Implementation of `Signatures`.

use super::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use super::interface::Signatures;
use super::types::{Callable, Listing, Signature, SignatureParam};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::go_names::types::Unresolved;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::word;
use crate::domain::syntax::service::{child, children, first_token_text, kind, nodes, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use ryo_language::TreeRead as _;
use ryo_language::{Count, Integer, ParameterKind, Position};

/// Stateless service implementing `Signatures`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SignaturesService;

/// Whether the list at `list` is written between brackets: the type parameters of a function or a type.
fn bracketed(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    list: Position,
) -> Option<Position> {
    children(tree, list)
        .next()
        .filter(|first| kind(tree, *first) == Kind::Token(Token::Lbrack))
}

/// The parts of the function type at `function_type`.
fn of_type(
    tree: &WalkedTree<'_, impl ryo_language::Instruments>,
    function_type: Position,
) -> Signature {
    let named = nodes(tree, function_type).any(|each| kind(tree, each) == Kind::Node(Node::Ident));
    let mut found = Signature::default();
    let mut passed = false;
    for each in nodes(tree, function_type) {
        if kind(tree, each) == Kind::Node(Node::Ident) {
            found.name = Some(each);
            passed = true;
            continue;
        }
        if kind(tree, each) == Kind::Node(Node::FieldList) {
            if named && !passed {
                found.receiver = Some(each);
            } else if bracketed(tree, each).is_some() {
                found.type_parameters = Some(each);
            } else if found.parameters.is_none() {
                found.parameters = Some(each);
            } else {
                found.results = Some(each);
            }
        }
    }
    found
}

/// How many nodes a field holds: all its names, and then their type.
fn held(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(nodes(tree, field).count())
}

/// How many names a field declares: all its nodes but the last, unless it has only one, which is a type.
fn named(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(usize::from(held(tree, field)).saturating_sub(1))
}

/// How many places a field takes in its list: one for each name, one for a field with none.
fn width(tree: &WalkedTree<'_, impl ryo_language::Instruments>, field: Position) -> Count {
    Count::from(usize::from(named(tree, field)).max(1))
}

/// The place of the parameter `offset` places after the first of a field that starts `before` places into its list.
fn place(before: Count, offset: Count) -> Integer {
    Integer::from(i64::try_from(usize::from(before) + usize::from(offset)).unwrap_or(i64::MAX))
}

impl Signatures for SignaturesService {
    fn signature(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function: Position,
    ) -> Signature {
        let Some(function_type) =
            nodes(tree, function).find(|each| kind(tree, *each) == Kind::Node(Node::FuncType))
        else {
            return Signature::default();
        };
        let mut found = of_type(tree, function_type);
        found.body = child(tree, function, Kind::Node(Node::BlockStmt));
        found
    }

    fn listing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Listing> {
        let holder = parent(tree, list);
        match kind(tree, holder) {
            Kind::Node(Node::StructType) => Some(Listing::Members),
            Kind::Node(Node::InterfaceType) => Some(Listing::Methods),
            Kind::Node(Node::TypeSpec) => Some(Listing::TypeParameters),
            Kind::Node(Node::FuncType) => {
                let parts = of_type(tree, holder);
                [
                    (parts.receiver, Listing::Receiver),
                    (parts.type_parameters, Listing::TypeParameters),
                    (parts.parameters, Listing::Parameters),
                    (parts.results, Listing::Results),
                ]
                .into_iter()
                .find(|(place, _)| *place == Some(list))
                .map(|(_, listing)| listing)
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }

    fn callable(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Callable> {
        let function_type = parent(tree, list);
        if kind(tree, function_type) != Kind::Node(Node::FuncType) {
            return None;
        }
        let holder = parent(tree, function_type);
        match kind(tree, holder) {
            Kind::Node(Node::FuncDecl | Node::FuncLit) => Some(Callable { callable: holder }),
            Kind::Node(Node::Field)
                if self.listing(tree, parent(tree, holder)) == Some(Listing::Methods) =>
            {
                Some(Callable { callable: holder })
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }
}

/// Worker-bound reader for signatures.
#[derive(Debug)]
pub(super) struct SignatureWriter<I, N> {
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
}
impl<I, N> SignatureWriter<I, N> {
    /// Bind this reader once for the worker.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}
impl<I: ryo_language::Instruments, N: GoNames> super::interface::WriteSignatures
    for SignatureWriter<I, N>
{
    fn function_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureWriter.function_rows)
            )));
        for &at in tree
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::FuncDecl)))
        {
            let Some(identifier) = SignaturesService.signature(tree, at).name else {
                continue;
            };
            let Some(name) = self.names.name_of(tree, words, identifier) else {
                continue;
            };
            rows.write(ryo_language::FunctionRow {
                id: node_cell(tree, at),
                name,
                file: tree.file,
                span: span_of(tree, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn parameter_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SignatureWriter.parameter_rows)
            )));
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Field))) {
            for parameter in self.parameters(tree, words, at) {
                let refinement = word(words, NameText::from(parameter.word.0));
                rows.write(ryo_language::ParameterRow {
                    id: node_cell(tree, parameter.named),
                    kind: parameter.kind,
                    refinement,
                    name: parameter.name,
                    ordinal: parameter.ordinal,
                    owner: node_cell(tree, parameter.callable),
                    file: tree.file,
                    span: span_of(tree, parameter.named),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}

impl<I, N: GoNames> SignatureWriter<I, N> {
    /// Read the parameters for this declaration.
    fn parameters<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &'a WalkWords<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = SignatureParam> + 'a {
        let list = parent(tree, field);
        let listed = SignaturesService
            .listing(tree, list)
            .zip(SignaturesService.callable(tree, list));
        let declared = named(tree, field);
        let declared_len = usize::from(declared);
        let rows = match listed.map(|(listing, _)| listing) {
            Some(Listing::Results) => declared,
            Some(Listing::Receiver | Listing::Parameters) if declared_len > 0 => declared,
            Some(Listing::Receiver | Listing::Parameters) => {
                Count::from(usize::from(held(tree, field)).min(1))
            }
            Some(Listing::Members | Listing::Methods | Listing::TypeParameters) | None => {
                Count::from(0_usize)
            }
        };
        let before = nodes(tree, list)
            .take_while(|each| *each != field)
            .fold(Count::from(0_usize), |total, each| {
                Count::from(usize::from(total) + usize::from(width(tree, each)))
            });
        let variadic = child(tree, field, Kind::Node(Node::Ellipsis)).is_some()
            || nodes(tree, field).any(|each| kind(tree, each) == Kind::Node(Node::Ellipsis));
        (0..usize::from(rows)).filter_map(move |offset| {
            let (listing, callable) = listed?;
            let (kind, word) = match listing {
                Listing::Receiver => (ParameterKind::Receiver, RECEIVER),
                Listing::Results => (ParameterKind::Result, RESULT),
                Listing::Parameters if variadic => (ParameterKind::VariadicPositional, VARIADIC),
                Listing::Parameters => (ParameterKind::Positional, PARAMETER),
                Listing::Members | Listing::Methods | Listing::TypeParameters => return None,
            };
            let (element, name) = if declared_len == 0 {
                (
                    nodes(tree, field).next()?,
                    self.names.unknown(Unresolved::Unnamed),
                )
            } else {
                let element = nodes(tree, field).nth(offset)?;
                (element, first_token_text(tree, symbols, element)?)
            };
            Some(SignatureParam {
                kind,
                word,
                named: element,
                name,
                ordinal: place(before, Count::from(offset)),
                callable: callable.callable,
            })
        })
    }
}
