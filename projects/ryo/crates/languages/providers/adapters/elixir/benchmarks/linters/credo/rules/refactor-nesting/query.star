load("elixir/credo/credo-directives.star", "suppress")

DEF_OPS = ["def", "defp", "defmacro"]
NEST_OPS = ["if", "unless", "case", "cond", "for", "with"]

def make_chain(is_root_anon, a1_anon, a2_anon):
    def_anc = ancestor("call").has(field("target", "identifier", static_name = DEF_OPS))
    anc2 = ancestor("anonymous-function").has(def_anc) if a2_anon else ancestor("call").has(field("target", "identifier", static_name = NEST_OPS), def_anc)
    anc1 = ancestor("anonymous-function").has(anc2) if a1_anon else ancestor("call").has(field("target", "identifier", static_name = NEST_OPS), anc2)
    if is_root_anon:
        n = select.ast("anonymous-function")
        return n.has(anc1).no(contains("call").has(field("target", "identifier", static_name = NEST_OPS))).has(ancestor_count(n, ["call", "anonymous-function"]).is_(ge(3)))
    n = select.ast("call")
    return n.has(field("target", "identifier", static_name = NEST_OPS), anc1).no(contains("call").has(field("target", "identifier", static_name = NEST_OPS))).has(ancestor_count(n, ["call", "anonymous-function"]).is_(ge(3)))

QUERY = query(
    [make_chain(r, a1, a2) for r in [False, True] for a1 in [False, True] for a2 in [False, True]],
    unless = select.ast(["call", "anonymous-function"]).has(contains("anonymous-function")),
    suppress = suppress(["Credo.Check.Refactor.Nesting"]),
)
