load("json/eslint-json/eslint-directives.star", "suppress")

def arm0():
    m = select.ast("member")
    k = field("name", "string")
    return m.has(k).has(m.static_name.matches(r"^[\s\x{FEFF}]*$")).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["no-empty-keys"]),
)
