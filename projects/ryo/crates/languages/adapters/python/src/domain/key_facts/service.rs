//! The `key_facts` service: classification of the parser's own constant expressions. Two constants have one key when Python
//! holds them equal as dictionary keys: numbers by exact value across `bool`, `int`, `float` and `complex`, a signed number and
//! `real ± imaginary` folded, strings by their decoded value, bytes, `None`, `...`, and tuples of keyed elements. The key words,
//! the number keys and the classes are the `constant_keys` and `constant_numbers` concepts'; the keys are interned exactly.

use super::interface::KeyFacts;
use super::types::{KeyBuild, KeyOutcome};
use crate::domain::model::types::{KeyClass, KeyWord, LiteralKind};

use crate::domain::constant_numbers::types::{
    Binary64, ExactInteger, NumberKey, NumericState, RealKey,
};
use crate::domain::model::types::{KeyTable, KeyTableState};

use crate::domain::model_view::types::PartState;
use crate::domain::node_projection::types::SyntaxFile;
use ruff_python_ast::{AnyNodeRef, Expr, ExprBinOp, ExprUnaryOp, Number, Operator, UnaryOp};
use ryo_language::{Count, KeyWordPush, NameText, Position};
use std::fmt::Write as _;

/// A real number with no imaginary part.
const fn real(value: RealKey) -> NumberKey {
    NumberKey {
        real: value,
        imaginary: RealKey::Integer(ExactInteger(0)),
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::IndexNodes
        + crate::domain::node_projection::interface::NodePositions
        + crate::domain::node_projection::interface::NodeWords,
    K: ryo_language::Keys,
    M: crate::domain::model::interface::Model,
    P: crate::domain::model::interface::PrepareKeyTable,
    C: crate::domain::constant_numbers::interface::ConstantNumbers,
> KeyFactsService<I, N, K, M, P, C>
{
    /// The class of an operand, when it has a key.
    fn class_of(&self, index: &KeyTable<KeyClass, KeyWord>, operand: &Expr) -> Option<KeyClass> {
        index
            .classes
            .get(usize::from(self.nodes.index_of(self.nodes.id_of(operand)?)))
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

    /// Stages one word into the pending key buffer.
    fn push_pending(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        word: KeyWord,
    ) -> Option<()> {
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
    fn numbered(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        number: NumberKey,
    ) -> KeyOutcome {
        if self.push_pending(build, KeyWord::Number(number)).is_none() {
            return KeyOutcome::NotConstant;
        }
        KeyOutcome::Numeric(NumericState::Number(number))
    }

    /// Intern the decoded bytes or string assembled in scratch.
    fn text_literal(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        kind: LiteralKind,
    ) -> KeyOutcome {
        let value = self
            .nodes
            .word(build.words, NameText::from(build.text.0.as_str()));
        if self
            .push_pending(build, KeyWord::Literal(kind, Some(value)))
            .is_none()
        {
            KeyOutcome::NotConstant
        } else {
            KeyOutcome::Constant
        }
    }
    /// Writes the key of a literal that is equal only to itself: its category and its value as a word of the file.
    fn literal(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        kind: LiteralKind,
        value: Option<NameText<'_>>,
    ) -> KeyOutcome {
        let value = value.map(|text| self.nodes.word(build.words, text));
        if self
            .push_pending(build, KeyWord::Literal(kind, value))
            .is_none()
        {
            KeyOutcome::NotConstant
        } else {
            KeyOutcome::Constant
        }
    }
}

/// The `key_facts` concept's implementation.
#[derive(Debug)]
pub(crate) struct KeyFactsService<I, N, K, M, P, C> {
    /// Syntax positions and projections.
    nodes: N,
    /// Intern structural keys.
    keys: K,
    /// Key table lifecycle.
    model: M,
    /// Preflight key table storage.
    preparer: P,
    /// Numeric normalization.
    numbers: C,

    /// Kit selected by the provider.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, K, M, P, C> KeyFactsService<I, N, K, M, P, C> {
    /// Bind one file pass at provider construction.
    #[must_use = "returns the bound expression pass"]
    pub(crate) const fn new(
        nodes: N,
        keys: K,
        model: M,
        preparer: P,
        numbers: C,
        instruments: I,
    ) -> Self {
        Self {
            nodes,
            keys,
            model,
            preparer,
            numbers,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::IndexNodes
        + crate::domain::node_projection::interface::NodePositions
        + crate::domain::node_projection::interface::NodeWords,
    K: ryo_language::Keys,
    M: crate::domain::model::interface::Model,
    P: crate::domain::model::interface::PrepareKeyTable,
    C: crate::domain::constant_numbers::interface::ConstantNumbers,
> KeyFacts for KeyFactsService<I, N, K, M, P, C>
{
    fn keyed(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        state: &mut PartState,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
    ) {
        if *state != PartState::Pending {
            return;
        }
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyFactsService.keyed)
            )));
        self.keys.clear_keys(&mut build.index.index);
        if self
            .preparer
            .prepare_key_table(build.index, Count::from(file.tree.nodes.len()))
            == KeyTableState::Partial
        {
            self.instruments.leave(mark, &[]);
            *state = PartState::Ready;
            return;
        }
        for (id, node) in file.tree.nodes.iter().enumerate().rev() {
            build.index.pending.clear();
            let number = match self.key_words(build, *node) {
                KeyOutcome::NotConstant if build.index.state == KeyTableState::Partial => break,
                KeyOutcome::NotConstant => continue,
                KeyOutcome::Constant => None,
                KeyOutcome::Numeric(numeric) => Some(numeric),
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
            let ryo_language::InternedKey::Representative(representative) =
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
        *state = PartState::Ready;
    }

    /// Writes the key of a signed number: the operand's number, negated under a minus.
    fn signed(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        operation: &ExprUnaryOp,
    ) -> KeyOutcome {
        let numbers = &self.numbers;
        let Some(mut number) = self.number_of(build.index, &operation.operand) else {
            return KeyOutcome::NotConstant;
        };
        match operation.op {
            UnaryOp::UAdd => {}
            UnaryOp::USub => {
                let Some(real_neg) = numbers.negate(number.real) else {
                    return KeyOutcome::NotConstant;
                };
                let Some(imag_neg) = numbers.negate(number.imaginary) else {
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
    fn folded(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        operation: &ExprBinOp,
    ) -> KeyOutcome {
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

    /// Writes the key of `node` into the key in hand and answers the number it stands for, if any;
    /// `KeyOutcome::NotConstant` for a node that is no constant Python compares by value.
    fn key_words(
        &self,
        build: &mut KeyBuild<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
    ) -> KeyOutcome {
        let numbers = &self.numbers;
        if let AnyNodeRef::ExprNumberLiteral(literal_number) = node {
            match &literal_number.value {
                Number::Int(integer) => {
                    if let Some(value) = integer.as_u64() {
                        self.numbered(
                            build,
                            real(RealKey::Integer(ExactInteger(i128::from(value)))),
                        )
                    } else {
                        build.text.0.clear();
                        let _written: std::fmt::Result = write!(build.text.0, "{integer}");
                        let value = self
                            .nodes
                            .word(build.words, NameText::from(build.text.0.as_str()));
                        if self
                            .push_pending(
                                build,
                                KeyWord::Literal(LiteralKind::Integer, Some(value)),
                            )
                            .is_none()
                        {
                            KeyOutcome::NotConstant
                        } else {
                            KeyOutcome::Numeric(NumericState::StructuralInteger)
                        }
                    }
                }
                Number::Float(value) => {
                    self.numbered(build, real(numbers.float_key(Binary64(*value))))
                }
                Number::Complex { real, imag } => self.numbered(
                    build,
                    NumberKey {
                        real: numbers.float_key(Binary64(*real)),
                        imaginary: numbers.float_key(Binary64(*imag)),
                    },
                ),
            }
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
            self.text_literal(build, LiteralKind::String)
        } else if let AnyNodeRef::ExprBytesLiteral(bytes) = node {
            build.text.0.clear();
            for byte in bytes.value.bytes() {
                let _written: std::fmt::Result = write!(build.text.0, "{byte:02x}");
            }
            self.text_literal(build, LiteralKind::Bytes)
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
