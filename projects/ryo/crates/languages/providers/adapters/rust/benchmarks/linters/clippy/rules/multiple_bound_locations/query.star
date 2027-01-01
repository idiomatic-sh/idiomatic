def arm0():
    n = child("name")
    t = child("path-type")
    return select.ast("fn").has(child("generic-param-list").has(child("type-param").has(n, child("type-bound-list").has(child()))), child("where-clause").has(child("where-pred").has(t, child("type-bound-list").has(child())))).has(n.text.is_(t.text)).emit(n)

def arm1():
    n = child("lifetime")
    t = child("lifetime")
    return select.ast("fn").has(child("generic-param-list").has(child("lifetime-param").has(n, child("type-bound-list").has(child()))), child("where-clause").has(child("where-pred").has(t, child("type-bound-list").has(child())))).has(n.text.is_(t.text)).emit(n)

def arm2():
    n = child("name")
    t = child("path-type")
    return select.ast("fn").has(child("generic-param-list").has(child("type-param").has(n, child("type-bound-list").has(child()))), child("where-clause").has(child("where-pred").has(t, child("for-binder")))).has(n.text.is_(t.text)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress_scoped("clippy::multiple_bound_locations,clippy::style,clippy::all"),
)
