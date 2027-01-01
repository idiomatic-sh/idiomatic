load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    v = select.ast("variable")
    return v.no(ancestor(["import-list", "exports", "signature"])).has(v.static_name.is_("liftM"))

def arm1():
    q = select.ast("qualified")
    return q.no(ancestor(["import-list", "exports", "signature"])).has(q.qualified_name.is_("Control.Monad.liftM"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Use fmap"]),
)
