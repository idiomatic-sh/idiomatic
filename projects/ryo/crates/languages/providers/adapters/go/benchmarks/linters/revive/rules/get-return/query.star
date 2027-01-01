load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = field("name", ["identifier", "field-identifier"])
    return select.ast(["function-declaration", "method-declaration"]).has(id).no(field("result"), field("parameters", "parameter-list").has(child("parameter-declaration").has(field("type", "qualified-type", qualified_name = "net/http.ResponseWriter").has(field("name", "type-identifier", text = "ResponseWriter"))))).has(id.static_name.matches(r"^(?:G|g)et[^a-z]"))

QUERY = query(
    arm0(),
    suppress = suppress(["get-return"]),
)
