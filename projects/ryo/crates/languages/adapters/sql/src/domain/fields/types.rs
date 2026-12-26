//! Closed SQL grammar field roles in kebab-case.

use ryo_language::FieldCode;

/// Incoming role of a child element under its parent SQL production.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Role {
    /// Unfielded edge (`FieldCode(0)`).
    #[default]
    None,
    /// `with`: CTE `WITH` clause of a query.
    With,
    /// `body`: query body (`SELECT`/`SET OPERATION`/`VALUES`), CTE body, or subquery body.
    Body,
    /// `from`: `FROM` clause of a `SELECT`.
    From,
    /// `where`: `WHERE` clause of a `SELECT`, `UPDATE`, or `DELETE`.
    Where,
    /// `group-by`: `GROUP BY` clause of a `SELECT`.
    GroupBy,
    /// `having`: `HAVING` clause of a `SELECT`.
    Having,
    /// `order-by`: `ORDER BY` clause of a query or window specification.
    OrderBy,
    /// `limit`: `LIMIT` / `FETCH` clause of a query.
    Limit,
    /// `offset`: `OFFSET` clause inside a limit specification.
    Offset,
    /// `alias`: table alias or column alias attached to a relation or projection item.
    Alias,
    /// `relation`: table factor of a `FROM` item or `JOIN` clause.
    Relation,
    /// `constraint`: `ON` or `USING` constraint of a `JOIN`.
    Constraint,
    /// `left`: left operand of a binary expression or set operation.
    Left,
    /// `right`: right operand of a binary expression or set operation.
    Right,
    /// `operand`: inner expression of a projection item, unary/cast/is-null/between/in/case/nested/order-by item.
    Operand,
    /// `condition`: boolean condition of a `WHERE`, `HAVING`, `JOIN ON`, or `WHEN` branch.
    Condition,
    /// `result`: result expression of a `WHEN` or `ELSE` branch.
    Result,
    /// `target-type`: target SQL data type of a `CAST` expression.
    TargetType,
    /// `argument`: argument expression of a function call.
    Argument,
    /// `window`: `OVER (...)` window specification of a function call.
    Window,
}

impl From<Role> for FieldCode {
    fn from(field: Role) -> Self {
        let code = match field {
            Role::None => 0_u16,
            Role::With => 1_u16,
            Role::Body => 2_u16,
            Role::From => 3_u16,
            Role::Where => 4_u16,
            Role::GroupBy => 5_u16,
            Role::Having => 6_u16,
            Role::OrderBy => 7_u16,
            Role::Limit => 8_u16,
            Role::Offset => 9_u16,
            Role::Alias => 10_u16,
            Role::Relation => 11_u16,
            Role::Constraint => 12_u16,
            Role::Left => 13_u16,
            Role::Right => 14_u16,
            Role::Operand => 15_u16,
            Role::Condition => 16_u16,
            Role::Result => 17_u16,
            Role::TargetType => 18_u16,
            Role::Argument => 19_u16,
            Role::Window => 20_u16,
        };
        FieldCode(code)
    }
}
