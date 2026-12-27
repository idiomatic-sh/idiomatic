//! Exhaustive iterative `DataType`, `ColumnDef`, `StructField`, and table-column dismantlers.

use super::dismantle::DismantleItem;
use super::format_type::match_leaf_data_type;
use sqlparser::ast::{
    ArrayElemTypeDef, ColumnDef, ColumnOption, DataType as Dt, EnumMember, JsonTableColumn,
    SqlOption, StructField, XmlTableColumn, XmlTableColumnOption,
};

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
