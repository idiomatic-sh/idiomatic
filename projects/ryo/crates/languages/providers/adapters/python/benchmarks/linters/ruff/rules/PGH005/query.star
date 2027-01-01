load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("value", "attribute")
    return select.ast("expr").has(a).has(a.static_name.is_(["assert_any_call", "assert_called", "assert_called_once", "assert_called_once_with", "assert_called_with", "assert_has_calls", "assert_not_called", "assert_awaited", "assert_awaited_once", "assert_awaited_with", "assert_awaited_once_with", "assert_any_await", "assert_has_awaits", "assert_not_awaited"])).emit(a)

def arm1():
    a = field("test", "attribute")
    return select.ast("assert").has(a).has(a.static_name.is_(["any_call", "called_once", "called_once_with", "called_with", "has_calls", "not_called", "awaited", "awaited_once", "awaited_with", "awaited_once_with", "any_await", "has_awaits", "not_awaited"])).emit(a)

def arm2():
    c = field("test", "call")
    a = field("func", "attribute")
    return select.ast("assert").has(c.has(a)).has(a.static_name.is_(["any_call", "called_once", "called_once_with", "called_with", "has_calls", "not_called", "awaited", "awaited_once", "awaited_with", "awaited_once_with", "any_await", "has_awaits", "not_awaited"])).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PGH005"]),
)
