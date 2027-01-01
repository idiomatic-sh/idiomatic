load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("select-item").has(parent("select").count(child("select-item"), gt(1)), field("operand", ["binary-expr", "unary-expr", "function-call", "case-expr", "cast-expr", "subquery-expr", "nested-expr", "is-null-expr", "between-expr", "in-list-expr", "in-subquery-expr", "exists-expr", "number-lit", "string-lit", "boolean-lit", "null-lit", "other-expr"])).no(field("alias", "column-alias")),
    suppress = suppress(["AL03"]),
)
