load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("binary-operator", op = ["==", "!=", "===", "!==", ">", "<", ">=", "<="]).has(field("left", "call", static_name = ["count", "length"], qualified_name = ["Enum.count", "Kernel.length"]), field("right", "integer", numeric_value = 0)),
        select.ast("binary-operator", op = ["==", "!=", "===", "!==", ">", "<", ">=", "<="]).has(field("left", "integer", numeric_value = 0), field("right", "call", static_name = ["count", "length"], qualified_name = ["Enum.count", "Kernel.length"])),
        select.ast("binary-operator", op = [">=", "<"]).has(field("left", "call", static_name = ["count", "length"], qualified_name = ["Enum.count", "Kernel.length"]), field("right", "integer", numeric_value = 1)),
        select.ast("binary-operator", op = ["<=", ">"]).has(field("left", "integer", numeric_value = 1), field("right", "call", static_name = ["count", "length"], qualified_name = ["Enum.count", "Kernel.length"])),
    ],
    suppress = suppress(["Credo.Check.Warning.ExpensiveEmptyEnumCheck"]),
)
