load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    fn_id = field("target", "identifier")
    return select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(child("call").has(fn_id.has(fn_id.static_name.matches(r"[A-Z]"), fn_id.static_name.matches(not_(r"^sigil_[A-Z]$")))).no(prior()))).emit(fn_id)

def arm1():
    fn_id = child("identifier")
    return select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(fn_id.has(fn_id.static_name.matches(r"[A-Z]"), fn_id.static_name.matches(not_(r"^sigil_[A-Z]$"))).no(prior()))).emit(fn_id)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Credo.Check.Readability.FunctionNames"]),
)
