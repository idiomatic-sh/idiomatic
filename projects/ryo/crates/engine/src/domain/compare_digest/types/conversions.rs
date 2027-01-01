//! Single-pass zero-suballocation canonical conversions for `ExtractPlan`, `ComparePlan`, and capabilities.

use super::{
    CapabilityAtoms, ComparePlanAtoms, CompareWork, CompareWorkBuf, ExtractPlanAtoms, GrammarAtoms,
    ProviderVocabAtoms, ProviderVocabDigestInput,
};
use crate::domain::match_digest::types::{
    CanonicalAtom, CanonicalByte, CanonicalCount, CanonicalI64, CanonicalText, CanonicalU16,
    CanonicalU32, CanonicalU64, MatchWork, MatchWorkBuf,
};
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareDistinct, CompareEmitAnchor, CompareEmitField, CompareEmitWitness, CompareExpr,
    ComparePlan, ComparePredicate, ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan,
    RelationColumnSchema, RelationSchema,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    FieldMultiplicity, GrammarClosure, PropertySupport, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxProperty,
};
use std::ops::AddAssign;

/// Fixed 4-byte little-endian IR root tag framing [`ExtractPlan`] canonical atom streams (`EPLN`).
const EXTRACT_PLAN_TAG: CanonicalU32 = CanonicalU32(0x4E4C_5045_u32);

/// Fixed 4-byte little-endian IR root tag framing [`ComparePlan`] canonical atom streams (`CPLN`).
const COMPARE_PLAN_TAG: CanonicalU32 = CanonicalU32(0x4E4C_5043_u32);

impl From<CompareCellType> for CanonicalByte {
    fn from(cell_type: CompareCellType) -> Self {
        Self(match cell_type {
            CompareCellType::Text => 0_u8,
            CompareCellType::Number => 1_u8,
            CompareCellType::File => 2_u8,
            CompareCellType::Span => 3_u8,
            CompareCellType::Witness => 4_u8,
        })
    }
}

impl From<&GrammarClosure> for GrammarAtoms {
    fn from(rule: &GrammarClosure) -> Self {
        let mut out = Vec::with_capacity(
            rule.children
                .len()
                .saturating_add(rule.descendants.len())
                .saturating_add(3_usize),
        );
        out.push(CanonicalAtom::U16(CanonicalU16(rule.root)));
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            rule.children.len(),
        ))));
        out.extend(
            rule.children
                .iter()
                .map(|&child| CanonicalAtom::U16(CanonicalU16(child))),
        );
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            rule.descendants.len(),
        ))));
        out.extend(
            rule.descendants
                .iter()
                .map(|&desc| CanonicalAtom::U16(CanonicalU16(desc))),
        );
        Self(out)
    }
}

impl From<&ProviderCapabilities> for CapabilityAtoms {
    fn from(caps: &ProviderCapabilities) -> Self {
        let ProviderCapabilities {
            supported_properties,
            token_properties,
            static_name_raw_bytes,
            string_decoded_source,
            multi_valued_fields,
            escape_introducers,
            binding_target_source,
            scoped_directives,
            binding_root_axis,
        } = *caps;
        const _: () = assert!(SyntaxProperty::ALL.len() <= 64_usize);
        let mut supported_bits = 0_u64;
        let mut token_bits = 0_u64;
        for (bit_idx, &prop) in SyntaxProperty::ALL.iter().enumerate() {
            if let Ok(shift) = u32::try_from(bit_idx) {
                if supported_properties[prop] == PropertySupport::Supported {
                    supported_bits |= 1_u64 << shift;
                }
                if token_properties[prop] == PropertySupport::Supported {
                    token_bits |= 1_u64 << shift;
                }
            }
        }
        let mut words = [0_u64; 8];
        for raw_idx in 0_u16..512_u16 {
            if multi_valued_fields[FieldCode(raw_idx)] == FieldMultiplicity::Multiple {
                let word_idx = usize::from(raw_idx >> 6_u32);
                let bit_shift = u32::from(raw_idx & 63_u16);
                if let Some(slot) = words.get_mut(word_idx) {
                    *slot |= 1_u64 << bit_shift;
                }
            }
        }
        let mut out = Vec::with_capacity(18_usize);
        out.push(CanonicalAtom::U64(CanonicalU64(supported_bits)));
        out.push(CanonicalAtom::U64(CanonicalU64(token_bits)));
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match static_name_raw_bytes {
                RawNameNormalization::Normalized => 0_u8,
                RawNameNormalization::VerbatimOrBackslashEscaped => 1_u8,
            },
        )));
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match string_decoded_source {
                StringDecodedSource::LocalSpan => 0_u8,
                StringDecodedSource::AliasResolved => 1_u8,
            },
        )));
        out.push(CanonicalAtom::U64(CanonicalU64(8_u64)));
        out.extend(
            words
                .into_iter()
                .map(|w| CanonicalAtom::U64(CanonicalU64(w))),
        );
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match escape_introducers {
                EscapeIntroducers::None => 0_u8,
                EscapeIntroducers::UnicodeEscapeOnly => 1_u8,
                EscapeIntroducers::HexUnicodeOrLineJoin => 2_u8,
                EscapeIntroducers::Backslash => 3_u8,
                EscapeIntroducers::BackslashAndAmpersand => 4_u8,
                EscapeIntroducers::DoubledQuote => 5_u8,
            },
        )));
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match binding_target_source {
                BindingTargetSource::Verbatim => 0_u8,
                BindingTargetSource::MayBeSynthetic => 1_u8,
            },
        )));
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match scoped_directives {
                DirectiveSupport::Unsupported => 0_u8,
                DirectiveSupport::ScopedAttributes => 1_u8,
            },
        )));
        out.push(CanonicalAtom::Byte(CanonicalByte(
            match binding_root_axis {
                BindingRootSupport::Unsupported => 0_u8,
                BindingRootSupport::Supported => 1_u8,
            },
        )));
        Self(out)
    }
}

impl<'a> From<&'a ExtractPlan> for ExtractPlanAtoms<'a> {
    fn from(plan: &'a ExtractPlan) -> Self {
        let ExtractPlan { clauses, schemas } = plan;
        let mut buf = CompareWorkBuf {
            match_buf: MatchWorkBuf {
                out: Vec::with_capacity(32_usize),
                stack: Vec::with_capacity(16_usize),
            },
            cmp_stack: Vec::with_capacity(
                clauses
                    .len()
                    .saturating_add(schemas.len())
                    .saturating_add(4_usize),
            ),
        };
        buf.match_buf.out.push(CanonicalAtom::U32(EXTRACT_PLAN_TAG));
        buf.cmp_stack
            .extend(schemas.iter().rev().map(CompareWork::Schema));
        buf.cmp_stack
            .push(CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(schemas.len()),
            ))));
        buf.cmp_stack
            .extend(clauses.iter().rev().map(CompareWork::ExtractClause));
        buf.cmp_stack
            .push(CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(clauses.len()),
            ))));
        loop {
            if let Some(mwork) = buf.match_buf.stack.pop() {
                buf.match_buf += mwork;
            } else if let Some(cwork) = buf.cmp_stack.pop() {
                buf += cwork;
            } else {
                break;
            }
        }
        Self(buf.match_buf.out)
    }
}

impl<'a> From<&'a ComparePlan> for ComparePlanAtoms<'a> {
    fn from(plan: &'a ComparePlan) -> Self {
        let ComparePlan { clauses } = plan;
        let mut buf = CompareWorkBuf {
            match_buf: MatchWorkBuf {
                out: Vec::with_capacity(32_usize),
                stack: Vec::new(),
            },
            cmp_stack: Vec::with_capacity(clauses.len().saturating_add(4_usize)),
        };
        buf.match_buf.out.push(CanonicalAtom::U32(COMPARE_PLAN_TAG));
        buf.match_buf
            .out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                clauses.len(),
            ))));
        buf.cmp_stack
            .extend(clauses.iter().rev().map(CompareWork::CompareClause));
        while let Some(cwork) = buf.cmp_stack.pop() {
            buf += cwork;
        }
        Self(buf.match_buf.out)
    }
}

impl<'a> AddAssign<CompareWork<'a>> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, work: CompareWork<'a>) {
        match work {
            CompareWork::Atom(atom) => self.match_buf.out.push(atom),
            CompareWork::ExtractClause(clause) => *self += clause,
            CompareWork::ExtractColumn(col) => *self += col,
            CompareWork::Schema(schema) => *self += schema,
            CompareWork::CompareClause(clause) => *self += clause,
            CompareWork::Pred(pred) => *self += pred,
            CompareWork::CountTail { comparison, rhs } => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(comparison)));
                self.cmp_stack.push(CompareWork::Expr(rhs));
            }
            CompareWork::Expr(expr) => *self += expr,
            CompareWork::WordRow(row) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        row.len(),
                    ))));
                self.match_buf.out.extend(
                    row.iter()
                        .map(|w| CanonicalAtom::Text(CanonicalText(w.as_ref()))),
                );
            }
        }
    }
}

impl AddAssign<CompareColumnRef> for CompareWorkBuf<'_> {
    fn add_assign(&mut self, col: CompareColumnRef) {
        let CompareColumnRef {
            binding,
            column,
            cell_type,
        } = col;
        self.match_buf
            .out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                binding.0,
            ))));
        self.match_buf
            .out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                column.0,
            ))));
        self.match_buf
            .out
            .push(CanonicalAtom::Byte(CanonicalByte::from(cell_type)));
    }
}

impl<'a> AddAssign<&'a ExtractClause> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, clause: &'a ExtractClause) {
        let ExtractClause {
            matcher,
            relation,
            columns,
        } = clause;
        self.cmp_stack
            .extend(columns.iter().rev().map(CompareWork::ExtractColumn));
        self.cmp_stack
            .push(CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(columns.len()),
            ))));
        self.cmp_stack
            .push(CompareWork::Atom(CanonicalAtom::Text(CanonicalText(
                relation.as_ref(),
            ))));
        self.match_buf.stack.push(MatchWork::Clause(matcher));
    }
}

impl<'a> AddAssign<&'a ExtractColumnPlan> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, col: &'a ExtractColumnPlan) {
        let ExtractColumnPlan {
            name,
            cell_type,
            expr,
        } = col;
        self.match_buf
            .out
            .push(CanonicalAtom::Text(CanonicalText(name.as_ref())));
        self.match_buf
            .out
            .push(CanonicalAtom::Byte(CanonicalByte::from(*cell_type)));
        match expr {
            ExtractExpr::Scalar(val) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.match_buf.stack.push(MatchWork::Value(val));
            }
            ExtractExpr::SlotSpan(slot) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
            }
            ExtractExpr::HullSpan(start, end) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        start.0,
                    ))));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        end.0,
                    ))));
            }
            ExtractExpr::EmittedSpan => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
            }
            ExtractExpr::WitnessIdentity => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(4_u8)));
            }
        }
    }
}

impl<'a> AddAssign<&'a RelationSchema> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, schema: &'a RelationSchema) {
        let RelationSchema { name, columns } = schema;
        self.match_buf
            .out
            .push(CanonicalAtom::Text(CanonicalText(name.as_ref())));
        self.match_buf
            .out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                columns.len(),
            ))));
        for RelationColumnSchema {
            name: col_name,
            cell_type,
        } in columns
        {
            self.match_buf
                .out
                .push(CanonicalAtom::Text(CanonicalText(col_name.as_ref())));
            self.match_buf
                .out
                .push(CanonicalAtom::Byte(CanonicalByte::from(*cell_type)));
        }
    }
}

impl<'a> AddAssign<&'a CompareClause> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, clause: &'a CompareClause) {
        let CompareClause {
            bindings,
            predicate,
            anchor,
            witness,
            fields,
        } = clause;
        self.match_buf
            .out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                bindings.len(),
            ))));
        for CompareBindingPlan { alias, relation } in bindings {
            self.match_buf
                .out
                .push(CanonicalAtom::Text(CanonicalText(alias.as_ref())));
            self.match_buf
                .out
                .push(CanonicalAtom::Text(CanonicalText(relation.as_ref())));
        }
        for CompareEmitField { name, expr } in fields.iter().rev() {
            self.cmp_stack.push(CompareWork::Expr(expr));
            self.cmp_stack
                .push(CompareWork::Atom(CanonicalAtom::Text(CanonicalText(
                    name.as_ref(),
                ))));
        }
        self.cmp_stack
            .push(CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(fields.len()),
            ))));
        match *witness {
            CompareEmitWitness::Absent => self
                .cmp_stack
                .push(CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte(0_u8)))),
            CompareEmitWitness::WitnessColumn(wcol) => {
                self.cmp_stack.extend([
                    CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte::from(wcol.cell_type))),
                    CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        wcol.column.0,
                    )))),
                    CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        wcol.binding.0,
                    )))),
                    CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte(1_u8))),
                ]);
            }
        }
        let (anchor_tag, col) = match *anchor {
            CompareEmitAnchor::SpanColumn(col) => (0_u8, col),
            CompareEmitAnchor::FileColumn(col) => (1_u8, col),
        };
        self.cmp_stack.extend([
            CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte::from(col.cell_type))),
            CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                col.column.0,
            )))),
            CompareWork::Atom(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                col.binding.0,
            )))),
            CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte(anchor_tag))),
            CompareWork::Pred(predicate),
        ]);
    }
}

impl<'a> AddAssign<&'a ComparePredicate> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, predicate: &'a ComparePredicate) {
        match predicate {
            ComparePredicate::True => self
                .match_buf
                .out
                .push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            ComparePredicate::And(left, right) | ComparePredicate::Or(left, right) => {
                let tag = if matches!(predicate, ComparePredicate::And(_, _)) {
                    1_u8
                } else {
                    2_u8
                };
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.cmp_stack.push(CompareWork::Pred(right));
                self.cmp_stack.push(CompareWork::Pred(left));
            }
            ComparePredicate::Compare(CompareComparison {
                left_expr,
                operator,
                right_expr,
            }) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
                self.cmp_stack.push(CompareWork::Expr(right_expr));
                self.cmp_stack
                    .push(CompareWork::Atom(CanonicalAtom::Byte(CanonicalByte::from(
                        *operator,
                    ))));
                self.cmp_stack.push(CompareWork::Expr(left_expr));
            }
            ComparePredicate::NotExists {
                relation,
                predicate: inner,
            }
            | ComparePredicate::Exists {
                relation,
                predicate: inner,
            } => {
                let tag = if matches!(predicate, ComparePredicate::NotExists { .. }) {
                    4_u8
                } else {
                    5_u8
                };
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::Text(CanonicalText(relation.as_ref())));
                self.cmp_stack.push(CompareWork::Pred(inner));
            }
            ComparePredicate::Count {
                relation,
                distinct,
                predicate: inner,
                comparison,
                rhs,
            } => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(6_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::Text(CanonicalText(relation.as_ref())));
                match *distinct {
                    CompareDistinct::AllRows => self
                        .match_buf
                        .out
                        .push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
                    CompareDistinct::Column(col) => {
                        self.match_buf
                            .out
                            .push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                        self.match_buf
                            .out
                            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                                col.0,
                            ))));
                    }
                }
                self.cmp_stack.push(CompareWork::CountTail {
                    comparison: *comparison,
                    rhs,
                });
                self.cmp_stack.push(CompareWork::Pred(inner));
            }
            ComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(7_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::Text(CanonicalText(edge_relation.as_ref())));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        src_column.0,
                    ))));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        dst_column.0,
                    ))));
                self.cmp_stack.push(CompareWork::Expr(to_expr));
                self.cmp_stack.push(CompareWork::Expr(from_expr));
            }
            ComparePredicate::ReachableCount {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                comparison,
                rhs,
            } => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(8_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::Text(CanonicalText(edge_relation.as_ref())));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        src_column.0,
                    ))));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        dst_column.0,
                    ))));
                self.cmp_stack.push(CompareWork::CountTail {
                    comparison: *comparison,
                    rhs,
                });
                self.cmp_stack.push(CompareWork::Expr(from_expr));
            }
        }
    }
}

impl<'a> AddAssign<&'a CompareExpr> for CompareWorkBuf<'a> {
    fn add_assign(&mut self, expr: &'a CompareExpr) {
        match expr {
            CompareExpr::Column(col) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                *self += *col;
            }
            CompareExpr::Text(w) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::Text(CanonicalText(w.as_ref())));
            }
            CompareExpr::Number(num) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::I64(CanonicalI64(i64::from(*num))));
            }
            CompareExpr::TextSet(words) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        words.len(),
                    ))));
                self.match_buf.out.extend(
                    words
                        .iter()
                        .map(|w| CanonicalAtom::Text(CanonicalText(w.as_ref()))),
                );
            }
            CompareExpr::NumberSet(nums) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(4_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        nums.len(),
                    ))));
                self.match_buf.out.extend(
                    nums.iter()
                        .map(|n| CanonicalAtom::I64(CanonicalI64(i64::from(*n)))),
                );
            }
            CompareExpr::Tuple(items) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(5_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        items.len(),
                    ))));
                self.cmp_stack
                    .extend(items.iter().rev().map(CompareWork::Expr));
            }
            CompareExpr::TupleSet(rows) => {
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(6_u8)));
                self.match_buf
                    .out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        rows.len(),
                    ))));
                self.cmp_stack
                    .extend(rows.iter().rev().map(|row| CompareWork::WordRow(row)));
            }
            CompareExpr::Concat(l, r) | CompareExpr::Add(l, r) | CompareExpr::Subtract(l, r) => {
                let tag = if matches!(expr, CompareExpr::Concat(_, _)) {
                    7_u8
                } else if matches!(expr, CompareExpr::Add(_, _)) {
                    14_u8
                } else {
                    15_u8
                };
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.cmp_stack.push(CompareWork::Expr(r));
                self.cmp_stack.push(CompareWork::Expr(l));
            }
            CompareExpr::Capture(inner, w)
            | CompareExpr::StripPrefix(inner, w)
            | CompareExpr::StripSuffix(inner, w) => {
                let tag = if matches!(expr, CompareExpr::Capture(_, _)) {
                    8_u8
                } else if matches!(expr, CompareExpr::StripPrefix(_, _)) {
                    10_u8
                } else {
                    11_u8
                };
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.cmp_stack
                    .push(CompareWork::Atom(CanonicalAtom::Text(CanonicalText(
                        w.as_ref(),
                    ))));
                self.cmp_stack.push(CompareWork::Expr(inner));
            }
            CompareExpr::Lower(inner)
            | CompareExpr::CharLen(inner)
            | CompareExpr::NaturalKey(inner) => {
                let tag = if matches!(expr, CompareExpr::Lower(_)) {
                    9_u8
                } else if matches!(expr, CompareExpr::CharLen(_)) {
                    12_u8
                } else {
                    13_u8
                };
                self.match_buf
                    .out
                    .push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.cmp_stack.push(CompareWork::Expr(inner));
            }
        }
    }
}

impl<'a> From<ProviderVocabDigestInput<'a>> for ProviderVocabAtoms<'a> {
    fn from(input: ProviderVocabDigestInput<'a>) -> Self {
        let mut out = Vec::new();
        out.push(CanonicalAtom::Text(input.language_name));
        out.push(CanonicalAtom::Text(input.provider_identity));
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.vocab.node_kinds.0,
        ))));
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.vocab.roots.len(),
        ))));
        out.extend(
            input
                .vocab
                .roots
                .iter()
                .map(|r| CanonicalAtom::Text(CanonicalText(r.0))),
        );
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.vocab.kinds.0.len(),
        ))));
        out.extend(
            input
                .vocab
                .kinds
                .0
                .iter()
                .map(|k| CanonicalAtom::Text(CanonicalText(k.0))),
        );
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.vocab.fields.0.len(),
        ))));
        out.extend(
            input
                .vocab
                .fields
                .0
                .iter()
                .map(|f| CanonicalAtom::Text(CanonicalText(f.0))),
        );
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.vocab.fixed.0.len(),
        ))));
        out.extend(
            input
                .vocab
                .fixed
                .0
                .iter()
                .map(|f| CanonicalAtom::Text(CanonicalText(f.0))),
        );
        out.push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
            input.grammar.len(),
        ))));
        out.extend(
            input
                .grammar
                .iter()
                .flat_map(|rule| GrammarAtoms::from(rule).0),
        );
        out.extend(CapabilityAtoms::from(input.capabilities).0);
        Self(out)
    }
}
