load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

OUTER_JOINS = ["left", "left-outer", "right", "right-outer", "full-outer"]

def arm0():
    j = select.ast("join", static_name = OUTER_JOINS)
    rel = field("relation", "table-ref")
    return j.has(
        rel.no(field("alias", "table-alias")),
        parent("table-with-joins").has(
            parent("from-clause").has(
                parent("select").has(
                    parent("query").no(
                        contains(["column-ref", "wildcard"], binding_id = rel.binding_id, start = lt(j.start)),
                        contains(["column-ref", "wildcard"], binding_id = rel.binding_id, start = ge(j.end)),
                    )
                ).no(contains(["column-ref", "wildcard"], outside = ["select", "from-clause"], qualified_name = ""))
            )
        ),
    ).emit(rel)

def arm1():
    j = select.ast("join", static_name = OUTER_JOINS)
    rel = field("relation", ["table-ref", "derived-table"])
    a = field("alias", "table-alias")
    return j.has(
        rel.has(a),
        parent("table-with-joins").has(
            parent("from-clause").has(
                parent("select").has(
                    parent("query").no(
                        contains(["column-ref", "wildcard"], binding_id = a.binding_id, start = lt(j.start)),
                        contains(["column-ref", "wildcard"], binding_id = a.binding_id, start = ge(j.end)),
                    )
                ).no(contains(["column-ref", "wildcard"], outside = ["select", "from-clause"], qualified_name = ""))
            )
        ),
    ).emit(rel)

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["ST11"]),
)
