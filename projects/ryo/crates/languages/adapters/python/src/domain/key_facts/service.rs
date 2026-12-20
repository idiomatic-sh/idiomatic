//! The `key_facts` service: classification of the parser's own constant expressions. Two constants have one key when Python
//! holds them equal as dictionary keys: numbers by exact value across `bool`, `int`, `float` and `complex`, a signed number and
//! `real ± imaginary` folded, strings by their decoded value, bytes, `None`, `...`, and tuples of keyed elements. The key words,
//! the number keys and the classes are the `constant_keys` and `constant_numbers` concepts'; the keys are interned exactly.
use super::interface::KeyFactsServicePort;
use super::types::{KeyBuild, KeyOutcome};
use crate::domain::constant_numbers::interface::ConstantNumbersServicePort;
use crate::domain::constant_numbers::types::{
    Binary64, ExactInteger, NumberKey, NumericState, RealKey,
};
use crate::domain::model::interface::ModelServicePort;

use crate::domain::model::types::{KeyClass, KeyTable, KeyTableState, KeyWord, LiteralKind};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ruff_python_ast::{AnyNodeRef, Expr, ExprBinOp, ExprUnaryOp, Number, Operator, UnaryOp};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::keys::types::InternedKey;
use ryo_language::author::concepts::keys::types::KeyWordPush;
use std::fmt::{Result as FmtResult, Write as _};

/// A real number with no imaginary part.
const fn real(value: RealKey) -> NumberKey {
    NumberKey {
        real: value,
        imaginary: RealKey::Integer(ExactInteger(0)),
    }
}

/// The `key_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct KeyFactsService<I, G, N, Voc, K, M> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Python numeric equivalence selected by the worker.
    numbers: N,
    /// Worker-selected key index operations.
    keys: K,
    /// Selected table growth and refusal policy.
    model: M,
    /// Kit selected by the provider.
    instruments: I,
}
impl<
    K: KeysServicePort,
    M: ModelServicePort,
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    N: ConstantNumbersServicePort,
> KeyFactsService<I, G, N, Voc, K, M>
{
    /// Bind one file pass at provider construction.
    #[must_use = "returns the bound expression pass"]
    pub(super) const fn new(
        spelling: Voc,
        nodes: G,
        numbers: N,
        keys: K,
        model: M,
        instruments: I,
    ) -> Self {
        Self {
            spelling,
            nodes,
            numbers,
            keys,
            model,
            instruments,
        }
    }

    /// Stages one word into the pending key buffer.
    fn push_pending(&self, build: &mut KeyBuild<'_>, word: KeyWord) -> Option<()> {
        if self
            .model
            .reserve_pending(build.index, Count::from(1_usize))
            == KeyTableState::Partial
        {
            return None;
        }
        build.index.pending.push(word);
        Some(())
    }

    /// Writes the key of a number and answers it.
    fn numbered(&self, build: &mut KeyBuild<'_>, number: NumberKey) -> KeyOutcome {
        if self.push_pending(build, KeyWord::Number(number)).is_none() {
            return KeyOutcome::NotConstant;
        }
        KeyOutcome::Numeric(NumericState::Number(number))
    }

    /// The class of an operand, when it has a key.
    fn class_of(&self, index: &KeyTable<KeyClass, KeyWord>, operand: &Expr) -> Option<KeyClass> {
        let crate::domain::node::types::NodePosition::Present(id) = self.nodes.id_of(operand)
        else {
            return None;
        };
        index
            .classes
            .get(usize::from(self.nodes.index_of(id)))
            .copied()
            .flatten()
    }

    /// The number an operand stands for, when it is one of exact value.
    fn number_of(&self, index: &KeyTable<KeyClass, KeyWord>, operand: &Expr) -> Option<NumberKey> {
        match self.class_of(index, operand)?.number? {
            NumericState::Number(number) => Some(number),
            NumericState::StructuralInteger => None,
        }
    }

    /// Writes the key of a literal that is equal only to itself: its category and its value as a word of the file.
    fn literal(
        &self,
        build: &mut KeyBuild<'_>,
        kind: LiteralKind,
        value: Option<NameText<'_>>,
    ) -> KeyOutcome {
        let value = value.map(|text| self.spelling.word(build.words, text));
        if self
            .push_pending(build, KeyWord::Literal(kind, value))
            .is_none()
        {
            KeyOutcome::NotConstant
        } else {
            KeyOutcome::Constant
        }
    }

    /// Fold a unary sign into a numeric key.
    fn signed(&self, build: &mut KeyBuild<'_>, operation: &ExprUnaryOp) -> KeyOutcome {
        let numbers = &self.numbers;
        let Some(mut number) = self.number_of(build.index, &operation.operand) else {
            return KeyOutcome::NotConstant;
        };
        match operation.op {
            UnaryOp::UAdd => {}
            UnaryOp::USub => {
                let crate::domain::constant_numbers::types::NegatedKey::Negated(real_neg) =
                    numbers.negate(number.real)
                else {
                    return KeyOutcome::NotConstant;
                };
                let crate::domain::constant_numbers::types::NegatedKey::Negated(imag_neg) =
                    numbers.negate(number.imaginary)
                else {
                    return KeyOutcome::NotConstant;
                };
                number.real = real_neg;
                number.imaginary = imag_neg;
            }
            UnaryOp::Invert | UnaryOp::Not => return KeyOutcome::NotConstant,
        }
        self.numbered(build, number)
    }

    /// Writes the key of `real ± imaginary`: a real number and an imaginary literal folded into one complex number.
    fn folded(&self, build: &mut KeyBuild<'_>, operation: &ExprBinOp) -> KeyOutcome {
        let numbers = &self.numbers;
        let Expr::NumberLiteral(right_literal) = &*operation.right else {
            return KeyOutcome::NotConstant;
        };
        if !matches!(right_literal.value, Number::Complex { .. }) {
            return KeyOutcome::NotConstant;
        }
        let minus = match operation.op {
            Operator::Add => false,
            Operator::Sub => true,
            Operator::Mult
            | Operator::MatMult
            | Operator::Div
            | Operator::Mod
            | Operator::Pow
            | Operator::LShift
            | Operator::RShift
            | Operator::BitOr
            | Operator::BitXor
            | Operator::BitAnd
            | Operator::FloorDiv => return KeyOutcome::NotConstant,
        };
        let Some(left) = self.number_of(build.index, &operation.left) else {
            return KeyOutcome::NotConstant;
        };
        let Some(right_number) = self.number_of(build.index, &operation.right) else {
            return KeyOutcome::NotConstant;
        };
        let zero = RealKey::Integer(ExactInteger(0));
        if left.imaginary != zero || right_number.real != zero {
            return KeyOutcome::NotConstant;
        }
        let imaginary = numbers.to_float(right_number.imaginary);
        self.numbered(
            build,
            NumberKey {
                real: numbers.float_key(numbers.to_float(left.real)),
                imaginary: numbers.float_key(if minus { -imaginary } else { imaginary }),
            },
        )
    }

    /// Encode a numeric literal and retain its exact numeric identity when representable.
    fn literal_number(&self, build: &mut KeyBuild<'_>, literal: &Number) -> KeyOutcome {
        let numbers = &self.numbers;
        match literal {
            Number::Int(integer) => {
                if let Some(value) = integer.as_u64() {
                    self.numbered(
                        build,
                        real(RealKey::Integer(ExactInteger(i128::from(value)))),
                    )
                } else {
                    build.text.0.clear();
                    let _written: FmtResult = write!(build.text.0, "{integer}");
                    let value = self
                        .spelling
                        .word(build.words, NameText::from(build.text.0.as_str()));
                    if self
                        .push_pending(build, KeyWord::Literal(LiteralKind::Integer, Some(value)))
                        .is_none()
                    {
                        KeyOutcome::NotConstant
                    } else {
                        KeyOutcome::Numeric(NumericState::StructuralInteger)
                    }
                }
            }
            Number::Float(value) => self.numbered(build, real(numbers.float_key(Binary64(*value)))),
            Number::Complex { real, imag } => self.numbered(
                build,
                NumberKey {
                    real: numbers.float_key(Binary64(*real)),
                    imaginary: numbers.float_key(Binary64(*imag)),
                },
            ),
        }
    }
    /// Writes the key of `node` into the key in hand and answers the number it stands for, if any;
    /// `KeyOutcome::NotConstant` for a node that is no constant Python compares by value.
    fn key_words(&self, build: &mut KeyBuild<'_>, node: AnyNodeRef<'_>) -> KeyOutcome {
        if let AnyNodeRef::ExprNumberLiteral(literal_number) = node {
            self.literal_number(build, &literal_number.value)
        } else if let AnyNodeRef::ExprBooleanLiteral(boolean) = node {
            self.numbered(
                build,
                real(RealKey::Integer(ExactInteger(i128::from(boolean.value)))),
            )
        } else if let AnyNodeRef::ExprStringLiteral(string) = node {
            build.text.0.clear();
            for part in &string.value {
                build.text.0.push_str(&part.value);
            }
            let value = self
                .spelling
                .word(build.words, NameText::from(build.text.0.as_str()));
            if self
                .push_pending(build, KeyWord::Literal(LiteralKind::String, Some(value)))
                .is_none()
            {
                KeyOutcome::NotConstant
            } else {
                KeyOutcome::Constant
            }
        } else if let AnyNodeRef::ExprBytesLiteral(bytes) = node {
            build.text.0.clear();
            for byte in bytes.value.bytes() {
                let _written: FmtResult = write!(build.text.0, "{byte:02x}");
            }
            let value = self
                .spelling
                .word(build.words, NameText::from(build.text.0.as_str()));
            if self
                .push_pending(build, KeyWord::Literal(LiteralKind::Bytes, Some(value)))
                .is_none()
            {
                KeyOutcome::NotConstant
            } else {
                KeyOutcome::Constant
            }
        } else if matches!(node, AnyNodeRef::ExprNoneLiteral(_)) {
            self.literal(build, LiteralKind::Null, None)
        } else if matches!(node, AnyNodeRef::ExprEllipsisLiteral(_)) {
            self.literal(build, LiteralKind::Ellipsis, None)
        } else if let AnyNodeRef::ExprTuple(tuple) = node {
            if self.push_pending(build, KeyWord::Tuple).is_none() {
                return KeyOutcome::NotConstant;
            }
            for element in &tuple.elts {
                let Some(class) = self.class_of(build.index, element) else {
                    return KeyOutcome::NotConstant;
                };
                if self
                    .push_pending(build, KeyWord::Child(class.representative))
                    .is_none()
                {
                    return KeyOutcome::NotConstant;
                }
            }
            if self.push_pending(build, KeyWord::EndTuple).is_none() {
                KeyOutcome::NotConstant
            } else {
                KeyOutcome::Constant
            }
        } else if let AnyNodeRef::ExprUnaryOp(operation) = node {
            self.signed(build, operation)
        } else if let AnyNodeRef::ExprBinOp(operation) = node {
            self.folded(build, operation)
        } else {
            KeyOutcome::NotConstant
        }
    }
}

impl<
    K: KeysServicePort,
    M: ModelServicePort,
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    N: ConstantNumbersServicePort,
> KeyFactsServicePort for KeyFactsService<I, G, N, Voc, K, M>
{
    fn keyed(&self, file: &SyntaxFile<'_>, build: &mut KeyBuild<'_>) -> KeyTableState {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyFactsService.keyed)
        )));
        self.keys.clear_keys(&mut build.index.index);
        if self
            .model
            .prepare_key_table(build.index, Count::from(file.tree.nodes.len()))
            == KeyTableState::Partial
        {
            self.instruments.leave(mark, &[]);
            return build.index.state;
        }
        for (id, node) in file.tree.nodes.iter().enumerate().rev() {
            build.index.pending.clear();
            let number = match self.key_words(build, *node) {
                KeyOutcome::NotConstant if build.index.state == KeyTableState::Partial => break,
                KeyOutcome::NotConstant => continue,
                KeyOutcome::Constant => None,
                KeyOutcome::Numeric(state) => Some(state),
            };
            let mut all_pushed = true;
            for staged in build.index.pending.iter().copied() {
                if self.keys.push_key_word(&mut build.index.index, staged)
                    == KeyWordPush::IndexPartial
                {
                    all_pushed = false;
                }
            }
            let at = Position::from(u32::try_from(id).unwrap_or(u32::MAX));
            let InternedKey::Representative(representative) =
                self.keys.intern_key(&mut build.index.index, at)
            else {
                self.model.refuse_key_table(build.index);
                break;
            };
            if all_pushed && let Some(slot) = build.index.classes.get_mut(id) {
                *slot = Some(KeyClass {
                    representative,
                    number,
                });
            }
        }
        self.instruments.leave(mark, &[]);
        build.index.state
    }
}
