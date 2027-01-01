load("go/revive/revive-directives.star", "suppress")

def arm0():
    alt = field("alternative", "block")
    return select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child("return-statement").last())), alt).emit(alt)

QUERY = query(
    arm0(),
    suppress = suppress(["indent-error-flow"]),
)
