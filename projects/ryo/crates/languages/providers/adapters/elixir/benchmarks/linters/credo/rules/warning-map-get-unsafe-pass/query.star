load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    mg = field("left", "call", static_name = "get", qualified_name = "Map.get")
    return select.ast("binary-operator", op = "|>").has(mg.has(child("arguments").count(child(), 2)), field("right", "call").has(field("target", "dot").has(field("left", "alias", qualified_name = "Enum")))).emit(mg)

def arm1():
    mg = field("right", "call", static_name = "get", qualified_name = "Map.get")
    return select.ast("binary-operator", op = "|>").has(field("left", "binary-operator", op = "|>").has(mg.has(child("arguments").count(child(), 1))), field("right", "call").has(field("target", "dot").has(field("left", "alias", qualified_name = "Enum")))).emit(mg)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Credo.Check.Warning.MapGetUnsafePass"]),
)
