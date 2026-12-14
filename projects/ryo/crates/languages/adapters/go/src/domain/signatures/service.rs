//! Implementation of `SignaturesServicePort`.

use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::go_names::types::Unresolved;
use crate::domain::nodes::types::Node;
use crate::domain::signature_lookup::constants::{PARAMETER, RECEIVER, RESULT, VARIADIC};
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signature_lookup::types::{Listing, SignatureParam};
use crate::domain::syntax::service::word;
use crate::domain::syntax::service::{child, first_token_text, kind, nodes, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::NameText;
use ryo_language::TreeRead as _;
use ryo_language::{Count, Integer, ParameterKind, Position};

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

/// Project rows using the worker's signatures lookup.
#[derive(Clone)]
pub(super) struct SignaturesService<I, R, N> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    signatures: R,
    /// Name resolution.
    names: N,
}
impl<I: ryo_language::Instruments, R: SignatureLookupServicePort, N: GoNamesServicePort>
    SignaturesService<I, R, N>
{
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, signatures: R, names: N) -> Self {
        Self {
            instruments,
            signatures,
            names,
        }
    }
    /// Read the parameters for this declaration.
    fn parameters<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &'a WalkWords<'_, impl ryo_language::Instruments>,
        field: Position,
    ) -> impl Iterator<Item = SignatureParam> + 'a {
        let list = parent(tree, field);
        let listed = self
            .signatures
            .listing(tree, list)
            .zip(self.signatures.callable(tree, list));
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

impl<I: ryo_language::Instruments, R: SignatureLookupServicePort, N: GoNamesServicePort>
    super::interface::SignaturesServicePort for SignaturesService<I, R, N>
{
    fn function_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::FunctionRow> + 'a {
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SignatureWriter.function_rows)
        )));
        tree.table
            .ids_of_kind(kind_bits(Kind::Node(Node::FuncDecl)))
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let identifier = self.signatures.signature(tree, at).name?;
                let name = self.names.name_of(tree, words, identifier)?;
                Some(ryo_language::FunctionRow {
                    id: node_cell(tree, at),
                    name,
                    file: tree.file,
                    span: span_of(tree, at),
                })
            })
    }
    fn parameter_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ParameterRow> + 'a {
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SignatureWriter.parameter_rows)
        )));
        tree.table
            .ids_of_kind(kind_bits(Kind::Node(Node::Field)))
            .iter()
            .flat_map(move |&at| self.parameters(tree, words, at))
            .map(move |parameter| {
                let _span = &measurement;
                let refinement = word(words, NameText::from(parameter.word.0));
                ryo_language::ParameterRow {
                    id: node_cell(tree, parameter.named),
                    kind: parameter.kind,
                    refinement,
                    name: parameter.name,
                    ordinal: parameter.ordinal,
                    owner: node_cell(tree, parameter.callable),
                    file: tree.file,
                    span: span_of(tree, parameter.named),
                }
            })
    }
}
