load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("derived-table").no(field("alias", "table-alias")),
    suppress = suppress(["AL10"]),
)
