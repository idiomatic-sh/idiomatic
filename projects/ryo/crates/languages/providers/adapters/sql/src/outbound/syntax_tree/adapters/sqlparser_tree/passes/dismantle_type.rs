//! Exhaustive iterative `DataType`, `ColumnDef`, `StructField`, and table-column dismantlers.

use super::dismantle_item::DismantleItem;
use sqlparser::ast::{
    ArrayElemTypeDef, ColumnDef, ColumnOption, DataType as Dt, EnumMember, JsonTableColumn,
    SqlOption, StructField, XmlTableColumn, XmlTableColumnOption,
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

/// Push nested AST expressions inside one `SqlOption` onto `wl`.
pub(super) fn dismantle_sql_option(opt: SqlOption, wl: &mut Vec<DismantleItem>) {
    match opt {
        SqlOption::KeyValue { value, .. } => wl.push(DismantleItem::Expr(Box::new(value))),
        SqlOption::Partition { for_values, .. } => {
            for expr in for_values {
                wl.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        SqlOption::Clustered(_)
        | SqlOption::Ident(_)
        | SqlOption::Comment(_)
        | SqlOption::TableSpace(_)
        | SqlOption::NamedParenthesizedList(_) => {}
    }
}

/// Push nested AST expressions inside a list of `SqlOption` items onto `wl`.
pub(super) fn dismantle_sql_options(opts: Vec<SqlOption>, wl: &mut Vec<DismantleItem>) {
    for opt in opts {
        dismantle_sql_option(opt, wl);
    }
}

/// Push nested `DataType` and `SqlOption` expressions inside one `StructField` onto `wl`.
pub(super) fn dismantle_struct_field(field: StructField, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::DataType(Box::new(field.field_type)));
    if let Some(opts) = field.options {
        for opt in opts {
            dismantle_sql_option(opt, wl);
        }
    }
}

/// Push nested `DataType` and option expressions inside one `ColumnDef` onto `wl`.
pub(super) fn dismantle_column_def(col: ColumnDef, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::DataType(Box::new(col.data_type)));
    for opt_def in col.options {
        match opt_def.option {
            ColumnOption::Default(expr)
            | ColumnOption::Materialized(expr)
            | ColumnOption::Alias(expr)
            | ColumnOption::OnUpdate(expr)
            | ColumnOption::Ephemeral(Some(expr))
            | ColumnOption::Generated {
                generation_expr: Some(expr),
                ..
            } => wl.push(DismantleItem::Expr(Box::new(expr))),
            ColumnOption::Check(check) => wl.push(DismantleItem::Expr(check.expr)),
            ColumnOption::Srid(expr) => wl.push(DismantleItem::Expr(expr)),
            ColumnOption::Options(opts) => dismantle_sql_options(opts, wl),
            ColumnOption::Null
            | ColumnOption::NotNull
            | ColumnOption::Ephemeral(None)
            | ColumnOption::PrimaryKey(_)
            | ColumnOption::Unique(_)
            | ColumnOption::ForeignKey(_)
            | ColumnOption::DialectSpecific(_)
            | ColumnOption::CharacterSet(_)
            | ColumnOption::Collation(_)
            | ColumnOption::Comment(_)
            | ColumnOption::Generated {
                generation_expr: None,
                ..
            }
            | ColumnOption::GenericOptions(_)
            | ColumnOption::Identity(_)
            | ColumnOption::OnConflict(_)
            | ColumnOption::Policy(_)
            | ColumnOption::Tags(_)
            | ColumnOption::Invisible => {}
        }
    }
}

/// Iteratively dismantle `JsonTableColumn` entries (including arbitrary `Nested` chains).
pub(super) fn dismantle_json_table_columns(
    columns: Vec<JsonTableColumn>,
    wl: &mut Vec<DismantleItem>,
) {
    let mut stack = columns;
    while let Some(col) = stack.pop() {
        match col {
            JsonTableColumn::Named(named) => {
                wl.push(DismantleItem::DataType(Box::new(named.r#type)));
            }
            JsonTableColumn::ForOrdinality(_) => {}
            JsonTableColumn::Nested(nested) => stack.extend(nested.columns),
        }
    }
}

/// Push nested `DataType` and expressions inside one `XmlTableColumn` onto `wl`.
pub(super) fn dismantle_xml_table_column(col: XmlTableColumn, wl: &mut Vec<DismantleItem>) {
    match col.option {
        XmlTableColumnOption::NamedInfo {
            r#type,
            path,
            default,
            ..
        } => {
            wl.push(DismantleItem::DataType(Box::new(r#type)));
            if let Some(expr) = path {
                wl.push(DismantleItem::Expr(Box::new(expr)));
            }
            if let Some(expr) = default {
                wl.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        XmlTableColumnOption::ForOrdinality => {}
    }
}

/// Exhaustively push all nested `DataType`, `ColumnDef`, and `Expr` children of `dt` onto `wl`.
pub(super) fn dismantle_data_type(dt: Dt, wl: &mut Vec<DismantleItem>) {
    match dt {
        Dt::Array(elem) => match elem {
            ArrayElemTypeDef::None => {}
            ArrayElemTypeDef::AngleBracket(inner)
            | ArrayElemTypeDef::SquareBracket(inner, _)
            | ArrayElemTypeDef::Parenthesis(inner)
            | ArrayElemTypeDef::ParenthesisNotNull(inner)
            | ArrayElemTypeDef::Qualified(inner, _) => wl.push(DismantleItem::DataType(inner)),
        },
        Dt::Zerofill(inner)
        | Dt::Collate(inner, _)
        | Dt::Nullable(inner)
        | Dt::LowCardinality(inner) => wl.push(DismantleItem::DataType(inner)),
        Dt::Map(key_ty, val_ty, _) => {
            wl.push(DismantleItem::DataType(key_ty));
            wl.push(DismantleItem::DataType(val_ty));
        }
        Dt::Struct(fields, _) | Dt::Tuple(fields) => {
            for field in fields {
                dismantle_struct_field(field, wl);
            }
        }
        Dt::Union(fields) => {
            for field in fields {
                wl.push(DismantleItem::DataType(Box::new(field.field_type)));
            }
        }
        Dt::Table(opt) => {
            for col in opt.into_iter().flatten() {
                dismantle_column_def(col, wl);
            }
        }
        Dt::NamedTable { columns: cols, .. } | Dt::Nested(cols) | Dt::Object(cols) => {
            for col in cols {
                dismantle_column_def(col, wl);
            }
        }
        Dt::Enum(members, _) => {
            for member in members {
                if let EnumMember::NamedValue(_, expr) = member {
                    wl.push(DismantleItem::Expr(Box::new(expr)));
                }
            }
        }
        match_leaf_data_type!() => {}
    }
}
