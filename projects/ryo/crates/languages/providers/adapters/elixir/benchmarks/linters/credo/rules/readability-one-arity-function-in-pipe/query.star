load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    id = field("right", "identifier")
    return select.ast("binary-operator", op = "|>").has(id).emit(id)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.OneArityFunctionInPipe"]),
)
