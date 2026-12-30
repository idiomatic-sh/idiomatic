//! Stack-safe iterative `sqlparser::ast::DataType` formatter writing directly into `decoded_text`.
//!
//! `sqlparser::ast::DataType::fmt` recurses through nested boxed array, map, struct, tuple, union,
//! table, nullable, low-cardinality, zerofill, and collate types. Formatting through an explicit
//! heap worklist guarantees O(1) native stack usage on arbitrarily deep type expressions such as
//! `INT[][][]...[]`.

use super::super::constants::{
    ESCAPED_SINGLE_QUOTE, FMT_ARRAY, FMT_ARRAY_LANGLE, FMT_ARRAY_LPAREN, FMT_ARRAY_TITLE_LPAREN,
    FMT_BRACKETS, FMT_COLLATE, FMT_COMMA_SPACE, FMT_ENUM, FMT_LBRACKET, FMT_LOW_CARD_LPAREN,
    FMT_MAP_LANGLE, FMT_MAP_LPAREN, FMT_MAP_TITLE_LPAREN, FMT_NESTED_LPAREN, FMT_NOT_NULL_RPAREN,
    FMT_NULLABLE_LPAREN, FMT_OBJECT_LPAREN, FMT_OPTIONS_LPAREN, FMT_RANGLE, FMT_RBRACKET,
    FMT_RPAREN, FMT_SPACE, FMT_SPACE_ARRAY, FMT_SPACE_ARRAY_LBRACKET, FMT_SPACE_TABLE_LPAREN,
    FMT_STRUCT, FMT_STRUCT_LANGLE, FMT_STRUCT_LPAREN, FMT_TABLE, FMT_TABLE_LPAREN,
    FMT_TUPLE_LPAREN, FMT_UNION_LPAREN, FMT_ZEROFILL,
};
use super::super::schemas;
use super::super::types::{
    DecodedRange, EnumWidth, SqlLabel, SqlSlice, SqlTextBuffer, TextBytePos, TypeSize,
};
use super::builder::SqlLowerCtx;
use core::fmt::{Result as FmtResult, Write as _};
use sqlparser::ast::{
    ArrayElemTypeDef, ColumnDef, ColumnOptionDef, DataType as Dt, EnumMember, Ident,
    MapBracketKind, ObjectName, SqlOption, StructBracketKind, StructField, UnionField,
};

/// Exhaustive pattern matching every non-recursive leaf `sqlparser::ast::DataType` variant.
macro_rules! match_leaf_data_type {
    () => {
        sqlparser::ast::DataType::Character(_)
            | sqlparser::ast::DataType::Char(_)
            | sqlparser::ast::DataType::CharacterVarying(_)
            | sqlparser::ast::DataType::CharVarying(_)
            | sqlparser::ast::DataType::Varchar(_)
            | sqlparser::ast::DataType::Nvarchar(_)
            | sqlparser::ast::DataType::Uuid
            | sqlparser::ast::DataType::CharacterLargeObject(_)
            | sqlparser::ast::DataType::CharLargeObject(_)
            | sqlparser::ast::DataType::Clob(_)
            | sqlparser::ast::DataType::Binary(_)
            | sqlparser::ast::DataType::Varbinary(_)
            | sqlparser::ast::DataType::Blob(_)
            | sqlparser::ast::DataType::TinyBlob
            | sqlparser::ast::DataType::MediumBlob
            | sqlparser::ast::DataType::LongBlob
            | sqlparser::ast::DataType::Bytes(_)
            | sqlparser::ast::DataType::Numeric(_)
            | sqlparser::ast::DataType::Decimal(_)
            | sqlparser::ast::DataType::DecimalUnsigned(_)
            | sqlparser::ast::DataType::BigNumeric(_)
            | sqlparser::ast::DataType::BigDecimal(_)
            | sqlparser::ast::DataType::Dec(_)
            | sqlparser::ast::DataType::DecUnsigned(_)
            | sqlparser::ast::DataType::Float(_)
            | sqlparser::ast::DataType::FloatUnsigned(_)
            | sqlparser::ast::DataType::TinyInt(_)
            | sqlparser::ast::DataType::TinyIntUnsigned(_)
            | sqlparser::ast::DataType::UTinyInt
            | sqlparser::ast::DataType::Int2(_)
            | sqlparser::ast::DataType::Int2Unsigned(_)
            | sqlparser::ast::DataType::SmallInt(_)
            | sqlparser::ast::DataType::SmallIntUnsigned(_)
            | sqlparser::ast::DataType::USmallInt
            | sqlparser::ast::DataType::MediumInt(_)
            | sqlparser::ast::DataType::MediumIntUnsigned(_)
            | sqlparser::ast::DataType::Int(_)
            | sqlparser::ast::DataType::Int4(_)
            | sqlparser::ast::DataType::Int8(_)
            | sqlparser::ast::DataType::Int16
            | sqlparser::ast::DataType::Int32
            | sqlparser::ast::DataType::Int64
            | sqlparser::ast::DataType::Int128
            | sqlparser::ast::DataType::Int256
            | sqlparser::ast::DataType::Integer(_)
            | sqlparser::ast::DataType::IntUnsigned(_)
            | sqlparser::ast::DataType::Int4Unsigned(_)
            | sqlparser::ast::DataType::IntegerUnsigned(_)
            | sqlparser::ast::DataType::HugeInt
            | sqlparser::ast::DataType::UHugeInt
            | sqlparser::ast::DataType::UInt8
            | sqlparser::ast::DataType::UInt16
            | sqlparser::ast::DataType::UInt32
            | sqlparser::ast::DataType::UInt64
            | sqlparser::ast::DataType::UInt128
            | sqlparser::ast::DataType::UInt256
            | sqlparser::ast::DataType::BigInt(_)
            | sqlparser::ast::DataType::BigIntUnsigned(_)
            | sqlparser::ast::DataType::UBigInt
            | sqlparser::ast::DataType::Int8Unsigned(_)
            | sqlparser::ast::DataType::Signed
            | sqlparser::ast::DataType::SignedInteger
            | sqlparser::ast::DataType::Unsigned
            | sqlparser::ast::DataType::UnsignedInteger
            | sqlparser::ast::DataType::Float4
            | sqlparser::ast::DataType::Float32
            | sqlparser::ast::DataType::Float64
            | sqlparser::ast::DataType::Real
            | sqlparser::ast::DataType::RealUnsigned
            | sqlparser::ast::DataType::Float8
            | sqlparser::ast::DataType::Double(_)
            | sqlparser::ast::DataType::DoubleUnsigned(_)
            | sqlparser::ast::DataType::DoublePrecision
            | sqlparser::ast::DataType::DoublePrecisionUnsigned
            | sqlparser::ast::DataType::Bool
            | sqlparser::ast::DataType::Boolean
            | sqlparser::ast::DataType::Date
            | sqlparser::ast::DataType::Date32
            | sqlparser::ast::DataType::Time(_, _)
            | sqlparser::ast::DataType::Datetime(_)
            | sqlparser::ast::DataType::Datetime64(_, _)
            | sqlparser::ast::DataType::Timestamp(_, _)
            | sqlparser::ast::DataType::TimestampNtz(_)
            | sqlparser::ast::DataType::Interval { .. }
            | sqlparser::ast::DataType::JSON
            | sqlparser::ast::DataType::JSONB
            | sqlparser::ast::DataType::Regclass
            | sqlparser::ast::DataType::Text
            | sqlparser::ast::DataType::TinyText
            | sqlparser::ast::DataType::MediumText
            | sqlparser::ast::DataType::LongText
            | sqlparser::ast::DataType::String(_)
            | sqlparser::ast::DataType::FixedString(_)
            | sqlparser::ast::DataType::Bytea
            | sqlparser::ast::DataType::Bit(_)
            | sqlparser::ast::DataType::BitVarying(_)
            | sqlparser::ast::DataType::VarBit(_)
            | sqlparser::ast::DataType::Custom(_, _)
            | sqlparser::ast::DataType::Set(_)
            | sqlparser::ast::DataType::Unspecified
            | sqlparser::ast::DataType::Trigger
            | sqlparser::ast::DataType::AnyType
            | sqlparser::ast::DataType::GeometricType(_)
            | sqlparser::ast::DataType::TsVector
            | sqlparser::ast::DataType::TsQuery
    };
}

/// Explicit worklist item for iterative `DataType` formatting.
#[derive(Clone, Copy)]
enum FormatStep<'a> {
    /// Format one `DataType` iteratively.
    Type(&'a Dt),
    /// Append a static SQL punctuation or keyword slice directly.
    Static(SqlLabel),
    /// Format a `u64` decimal size or bit width.
    Size(TypeSize),
    /// Format an `ObjectName`.
    ObjectName(&'a ObjectName),
    /// Format an `Ident`.
    Ident(&'a Ident),
    /// Format one `StructField` (`[name ]field_type[ OPTIONS(...)]`).
    StructField(&'a StructField),
    /// Format one `UnionField` (`field_name field_type`).
    UnionField(&'a UnionField),
    /// Format one `ColumnDef` (`name[ data_type][ options...]`).
    ColumnDef(&'a ColumnDef),
    /// Format a slice of `ColumnOptionDef` values prefixed by spaces.
    ColumnOptions(&'a [ColumnOptionDef]),
    /// Format a slice of `SqlOption` values inside ` OPTIONS(...)`.
    StructOptions(&'a [SqlOption]),
}

/// Optional bit width on a SQL `ENUM` data type.
#[derive(Clone, Copy)]
enum EnumBits {
    /// Unsized `ENUM(...)`.
    Plain,
    /// Bit-sized `ENUM8(...)` / `ENUM16(...)`.
    Width(EnumWidth),
}

/// Stateful iterative `DataType` formatter bundling output buffer and explicit worklist stack.
struct DataTypeFormatter<'out, 'dt> {
    /// Destination UTF-8 buffer inside `SqlStorage::decoded_text`.
    out: &'out mut SqlTextBuffer,
    /// Explicit LIFO formatting worklist.
    stack: Vec<FormatStep<'dt>>,
}

impl<'dt> DataTypeFormatter<'_, 'dt> {
    /// Push comma-separated `StructField` formatting steps onto `self.stack` in reverse output order.
    fn push_struct_fields(&mut self, fields: &'dt [StructField]) {
        for (idx, field) in fields.iter().enumerate().rev() {
            self.stack.push(FormatStep::StructField(field));
            if idx > 0_usize {
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_COMMA_SPACE)));
            }
        }
    }

    /// Push comma-separated `ColumnDef` formatting steps onto `self.stack` in reverse output order.
    fn push_column_defs(&mut self, cols: &'dt [ColumnDef]) {
        for (idx, col) in cols.iter().enumerate().rev() {
            self.stack.push(FormatStep::ColumnDef(col));
            if idx > 0_usize {
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_COMMA_SPACE)));
            }
        }
    }

    /// Push recursive `ArrayElemTypeDef` steps onto `self.stack`, or write `ARRAY` when elementless.
    fn expand_array(&mut self, elem: &'dt ArrayElemTypeDef) {
        match elem {
            ArrayElemTypeDef::None => self.out.0.push_str(FMT_ARRAY),
            ArrayElemTypeDef::SquareBracket(inner, None) => {
                self.stack.push(FormatStep::Static(SqlLabel(FMT_BRACKETS)));
                self.stack.push(FormatStep::Type(inner));
            }
            ArrayElemTypeDef::SquareBracket(inner, Some(size)) => {
                self.stack.push(FormatStep::Static(SqlLabel(FMT_RBRACKET)));
                self.stack.push(FormatStep::Size(TypeSize(*size)));
                self.stack.push(FormatStep::Static(SqlLabel(FMT_LBRACKET)));
                self.stack.push(FormatStep::Type(inner));
            }
            ArrayElemTypeDef::AngleBracket(inner) => {
                self.stack.push(FormatStep::Static(SqlLabel(FMT_RANGLE)));
                self.stack.push(FormatStep::Type(inner));
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_ARRAY_LANGLE)));
            }
            ArrayElemTypeDef::Parenthesis(inner) => {
                self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
                self.stack.push(FormatStep::Type(inner));
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_ARRAY_TITLE_LPAREN)));
            }
            ArrayElemTypeDef::ParenthesisNotNull(inner) => {
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_NOT_NULL_RPAREN)));
                self.stack.push(FormatStep::Type(inner));
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_ARRAY_LPAREN)));
            }
            ArrayElemTypeDef::Qualified(inner, None) => {
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_SPACE_ARRAY)));
                self.stack.push(FormatStep::Type(inner));
            }
            ArrayElemTypeDef::Qualified(inner, Some(size)) => {
                self.stack.push(FormatStep::Static(SqlLabel(FMT_RBRACKET)));
                self.stack.push(FormatStep::Size(TypeSize(*size)));
                self.stack
                    .push(FormatStep::Static(SqlLabel(FMT_SPACE_ARRAY_LBRACKET)));
                self.stack.push(FormatStep::Type(inner));
            }
        }
    }

    /// Write an SQL single-quoted string with embedded single quotes escaped as `''`.
    fn write_single_quoted(&mut self, text: SqlSlice<'_>) {
        self.out.0.push('\'');
        for ch in text.0.chars() {
            if ch == '\'' {
                self.out.0.push_str(ESCAPED_SINGLE_QUOTE);
            } else {
                self.out.0.push(ch);
            }
        }
        self.out.0.push('\'');
    }

    /// Format `DataType::Enum` iteratively across its member list.
    fn format_enum(&mut self, vals: &[EnumMember], bits: EnumBits) -> FmtResult {
        self.out.0.push_str(FMT_ENUM);
        if let EnumBits::Width(width) = bits {
            write!(self.out.0, "{}", width.0)?;
        }
        self.out.0.push('(');
        for (idx, member) in vals.iter().enumerate() {
            if idx > 0_usize {
                self.out.0.push_str(FMT_COMMA_SPACE);
            }
            match member {
                EnumMember::Name(name) => self.write_single_quoted(SqlSlice(name.as_str())),
                EnumMember::NamedValue(name, value) => {
                    self.write_single_quoted(SqlSlice(name.as_str()));
                    write!(self.out.0, " = {value}")?;
                }
            }
        }
        self.out.0.push(')');
        Ok(())
    }

    /// Expand compound `DataType` variants (`Struct`, `Tuple`, `Union`, `Table`, `NamedTable`, `Nested`, `Object`, `Map`).
    fn expand_compound_type(&mut self, dt: &'dt Dt) {
        if let Dt::Map(key_ty, val_ty, bracket) = dt {
            let (open, close) = match bracket {
                MapBracketKind::Parentheses => (FMT_MAP_TITLE_LPAREN, FMT_RPAREN),
                MapBracketKind::ParenthesesNotNull => (FMT_MAP_LPAREN, FMT_NOT_NULL_RPAREN),
                MapBracketKind::AngleBrackets => (FMT_MAP_LANGLE, FMT_RANGLE),
            };
            self.stack.push(FormatStep::Static(SqlLabel(close)));
            self.stack.push(FormatStep::Type(val_ty));
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_COMMA_SPACE)));
            self.stack.push(FormatStep::Type(key_ty));
            self.stack.push(FormatStep::Static(SqlLabel(open)));
        } else if let Dt::Struct(fields, bracket) = dt {
            if fields.is_empty() {
                self.out.0.push_str(FMT_STRUCT);
            } else {
                let (open, close) = match bracket {
                    StructBracketKind::Parentheses => (FMT_STRUCT_LPAREN, FMT_RPAREN),
                    StructBracketKind::AngleBrackets => (FMT_STRUCT_LANGLE, FMT_RANGLE),
                };
                self.stack.push(FormatStep::Static(SqlLabel(close)));
                self.push_struct_fields(fields);
                self.stack.push(FormatStep::Static(SqlLabel(open)));
            }
        } else if let Dt::Tuple(fields) = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            self.push_struct_fields(fields);
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_TUPLE_LPAREN)));
        } else if let Dt::Union(fields) = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            for (idx, field) in fields.iter().enumerate().rev() {
                self.stack.push(FormatStep::UnionField(field));
                if idx > 0_usize {
                    self.stack
                        .push(FormatStep::Static(SqlLabel(FMT_COMMA_SPACE)));
                }
            }
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_UNION_LPAREN)));
        } else if let Dt::Table(Some(cols)) = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            self.push_column_defs(cols);
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_TABLE_LPAREN)));
        } else if let Dt::NamedTable { name, columns } = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            self.push_column_defs(columns);
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_SPACE_TABLE_LPAREN)));
            self.stack.push(FormatStep::ObjectName(name));
        } else if let Dt::Nested(cols) = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            self.push_column_defs(cols);
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_NESTED_LPAREN)));
        } else if let Dt::Object(cols) = dt {
            self.stack.push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
            self.push_column_defs(cols);
            self.stack
                .push(FormatStep::Static(SqlLabel(FMT_OBJECT_LPAREN)));
        } else {
            // Routed exclusively from matching arms in `intern_data_type`.
        }
    }

    /// Execute one non-`Type` formatting step (text, identifier, field, column def, or options).
    fn step_non_type(&mut self, step: FormatStep<'dt>) -> FmtResult {
        match step {
            FormatStep::Type(_) => Ok(()),
            FormatStep::Static(text) => {
                self.out.0.push_str(text.0);
                Ok(())
            }
            FormatStep::Size(num) => write!(self.out.0, "{}", num.0),
            FormatStep::ObjectName(obj) => write!(self.out.0, "{obj}"),
            FormatStep::Ident(ident) => write!(self.out.0, "{ident}"),
            FormatStep::StructField(field) => {
                if let Some(options) = field.options.as_deref() {
                    self.stack.push(FormatStep::StructOptions(options));
                }
                self.stack.push(FormatStep::Type(&field.field_type));
                if let Some(name) = field.field_name.as_ref() {
                    self.stack.push(FormatStep::Static(SqlLabel(FMT_SPACE)));
                    self.stack.push(FormatStep::Ident(name));
                }
                Ok(())
            }
            FormatStep::UnionField(field) => {
                self.stack.push(FormatStep::Type(&field.field_type));
                self.stack.push(FormatStep::Static(SqlLabel(FMT_SPACE)));
                self.stack.push(FormatStep::Ident(&field.field_name));
                Ok(())
            }
            FormatStep::ColumnDef(col) => {
                if !col.options.is_empty() {
                    self.stack.push(FormatStep::ColumnOptions(&col.options));
                }
                if col.data_type != Dt::Unspecified {
                    self.stack.push(FormatStep::Type(&col.data_type));
                    self.stack.push(FormatStep::Static(SqlLabel(FMT_SPACE)));
                }
                self.stack.push(FormatStep::Ident(&col.name));
                Ok(())
            }
            FormatStep::ColumnOptions(opts) => {
                for opt in opts {
                    write!(self.out.0, " {opt}")?;
                }
                Ok(())
            }
            FormatStep::StructOptions(opts) => {
                self.out.0.push_str(FMT_OPTIONS_LPAREN);
                for (idx, opt) in opts.iter().enumerate() {
                    if idx > 0_usize {
                        self.out.0.push_str(FMT_COMMA_SPACE);
                    }
                    write!(self.out.0, "{opt}")?;
                }
                self.out.0.push(')');
                Ok(())
            }
        }
    }
}

/// Format `data_type` iteratively directly into `ctx.storage.decoded_text` in O(1) native stack.
pub(super) fn intern_data_type(ctx: &mut SqlLowerCtx<'_>, data_type: &Dt) -> DecodedRange {
    let start = schemas::checked_u32(ctx.storage.decoded_text.0.len());
    let mut formatter = DataTypeFormatter {
        out: &mut ctx.storage.decoded_text,
        stack: Vec::with_capacity(8_usize),
    };
    formatter.stack.push(FormatStep::Type(data_type));
    while let Some(step) = formatter.stack.pop() {
        let res = match step {
            FormatStep::Type(dt) => match dt {
                Dt::Array(elem) => {
                    formatter.expand_array(elem);
                    Ok(())
                }
                Dt::Zerofill(inner) => {
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_ZEROFILL)));
                    formatter.stack.push(FormatStep::Type(inner));
                    Ok(())
                }
                Dt::Collate(inner, collation) => {
                    formatter.stack.push(FormatStep::ObjectName(collation));
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_COLLATE)));
                    formatter.stack.push(FormatStep::Type(inner));
                    Ok(())
                }
                Dt::Nullable(inner) => {
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
                    formatter.stack.push(FormatStep::Type(inner));
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_NULLABLE_LPAREN)));
                    Ok(())
                }
                Dt::LowCardinality(inner) => {
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_RPAREN)));
                    formatter.stack.push(FormatStep::Type(inner));
                    formatter
                        .stack
                        .push(FormatStep::Static(SqlLabel(FMT_LOW_CARD_LPAREN)));
                    Ok(())
                }
                Dt::Map(_, _, _)
                | Dt::Struct(_, _)
                | Dt::Tuple(_)
                | Dt::Union(_)
                | Dt::Table(Some(_))
                | Dt::NamedTable { .. }
                | Dt::Nested(_)
                | Dt::Object(_) => {
                    formatter.expand_compound_type(dt);
                    Ok(())
                }
                Dt::Table(None) => {
                    formatter.out.0.push_str(FMT_TABLE);
                    Ok(())
                }
                Dt::Enum(vals, bits) => {
                    let width = bits.map_or(EnumBits::Plain, |w| EnumBits::Width(EnumWidth(w)));
                    formatter.format_enum(vals, width)
                }
                leaf @ match_leaf_data_type!() => write!(formatter.out.0, "{leaf}"),
            },
            step @ (FormatStep::Static(_)
            | FormatStep::Size(_)
            | FormatStep::ObjectName(_)
            | FormatStep::Ident(_)
            | FormatStep::StructField(_)
            | FormatStep::UnionField(_)
            | FormatStep::ColumnDef(_)
            | FormatStep::ColumnOptions(_)
            | FormatStep::StructOptions(_)) => formatter.step_non_type(step),
        };
        if res.is_err() {
            return DecodedRange::Absent;
        }
    }
    let end = schemas::checked_u32(ctx.storage.decoded_text.0.len());
    if start == end {
        DecodedRange::Absent
    } else {
        DecodedRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }
}
