load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("wildcard").has(parent("select-item").has(parent("select").has(parent("query").has(parent("script")), field("from", "from-clause").has(child("table-with-joins").has(field("relation", "table-ref").no(declaration("cte"))))))),
    suppress = suppress(["AM04"]),
)
