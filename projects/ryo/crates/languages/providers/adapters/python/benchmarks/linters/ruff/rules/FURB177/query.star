load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("func", "attribute")
    pf = field("func", ["name", "attribute"])
    return select.ast("call").has(
        a.has(
            field("value", "call").has(pf).no(
                child("call-arguments").count(child(not_("keyword")), gt(1)),
                child("call-arguments").has(child(not_(["constant", "keyword"]))),
                child("call-arguments").has(child("constant").no(child("string-part"))),
                child("call-arguments").has(child("constant", string_decoded = not_(["", "."])).has(child("string-part"))),
            ),
        ),
    ).no(child("call-arguments").has(child())).has(a.static_name.is_("resolve"), pf.qualified_name.is_("pathlib.Path"))

QUERY = query(
    arm0(),
    suppress = suppress(["FURB177"]),
)
