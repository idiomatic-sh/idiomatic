load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("type-name", "identifier", text = ["Number", "String", "Boolean", "Symbol", "BigInt", "Object"])
    return select.ast("ts-type-reference").has(n).has(n.binding_state.is_(["unbound", "builtin"])).emit(n)

def arm1():
    n = field("expression", "identifier", text = ["Number", "String", "Boolean", "Symbol", "BigInt", "Object"])
    return select.ast(["ts-interface-heritage", "ts-class-implements"]).has(n).has(n.binding_state.is_(["unbound", "builtin"])).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-wrapper-object-types"]),
)
