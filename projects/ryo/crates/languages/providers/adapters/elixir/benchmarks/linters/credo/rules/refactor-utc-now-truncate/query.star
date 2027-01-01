load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(child("arguments").has(child("call", static_name = "utc_now", qualified_name = ["DateTime.utc_now", "NaiveDateTime.utc_now", "Time.utc_now"]).no(prior())).count(child(), 2)).has(c.static_name.is_("truncate"), c.qualified_name.is_(["DateTime.truncate", "NaiveDateTime.truncate", "Time.truncate"]))

def arm1():
    r = field("right", "call", static_name = "truncate", qualified_name = ["DateTime.truncate", "NaiveDateTime.truncate", "Time.truncate"])
    return select.ast("binary-operator", op = "|>").has(field("left", "call", static_name = "utc_now", qualified_name = ["DateTime.utc_now", "NaiveDateTime.utc_now", "Time.utc_now"]), r.has(child("arguments").count(child(), 1))).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Credo.Check.Refactor.UtcNowTruncate"]),
)
