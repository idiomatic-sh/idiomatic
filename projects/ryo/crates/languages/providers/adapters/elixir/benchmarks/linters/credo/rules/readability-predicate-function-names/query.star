load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    fn_id = field("target", "identifier")
    return select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(child("call").has(fn_id.has(fn_id.static_name.matches(r"^is_"))).no(prior()))).no(prev("unary-operator", op = "@", static_name = "impl")).emit(fn_id)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.PredicateFunctionNames"]),
)
