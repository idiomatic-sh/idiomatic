load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(
        child("call-arguments").has(child(not_("keyword"))),
        child("call-arguments").has(child("keyword", static_name = ["expected_exception", "match", "check"]).has(field("arg", "identifier"))),
    ).has(f.qualified_name.is_("pytest.raises")).emit(f)

QUERY = query(
    arm0(),
    suppress = suppress(["PT010"]),
)
