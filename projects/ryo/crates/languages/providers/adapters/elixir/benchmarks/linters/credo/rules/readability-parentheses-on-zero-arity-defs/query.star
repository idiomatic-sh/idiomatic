load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    head = child("call")
    return select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(head.has(field("target", "identifier", static_name = not_("unquote")), child("arguments").count(child(), 0)).no(prior()))).emit(head)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.ParenthesesOnZeroArityDefs"]),
)
