load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = field("right", "call")
    return select.ast("binary-operator", op = "|>").has(c.has(field("target", "dot").has(field("left", "alias", qualified_name = "String"))), parent(["do-block", "else-block", "rescue-block", "catch-block", "after-block", "body", "block"]), before(["call", "binary-operator", "unary-operator", "identifier", "alias", "atom", "integer", "float", "string", "list", "tuple", "map", "bitstring", "boolean", "nil", "char", "charlist", "sigil", "quoted-atom", "anonymous-function", "access-call", "dot", "block"]).first(), ancestor("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro"]))).emit(c)

QUERY = query(
    [
        select.ast("call").has(field("target", "dot").has(field("left", "alias", qualified_name = "String")), parent(["do-block", "else-block", "rescue-block", "catch-block", "after-block", "body", "block"]), before(["call", "binary-operator", "unary-operator", "identifier", "alias", "atom", "integer", "float", "string", "list", "tuple", "map", "bitstring", "boolean", "nil", "char", "charlist", "sigil", "quoted-atom", "anonymous-function", "access-call", "dot", "block"]).first(), ancestor("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro"]))),
        arm0(),
    ],
    suppress = suppress(["Credo.Check.Warning.UnusedStringOperation"]),
)
