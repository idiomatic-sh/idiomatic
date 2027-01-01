load("json/eslint-json/eslint-directives.star", "suppress")

def arm0():
    k = field("name", "string")
    return select.ast("member").has(k, after_same("static_name", "member")).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["no-duplicate-keys"]),
)
