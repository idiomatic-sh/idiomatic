load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    a = field("left", "alias")
    m = ancestor("call")
    return select.ast("call").has(field("target", "dot").has(a, field("right", "identifier", static_name = not_(["alias", "unquote"]))), m.has(field("target", "identifier", static_name = "defmodule"))).no(ancestor("unary-operator", op = "@")).has(a.static_name.matches(r"\."), a.static_name.matches(not_(r"^(?:File|IO|Inspect|Kernel|Macro|Supervisor|Task|Version)\.")), a.static_name.matches(not_(r"\.(?:Access|Agent|Application|Atom|Base|Behaviour|Bitwise|Code|Date|DateTime|Dict|Enum|Exception|File|Float|GenEvent|GenServer|HashDict|HashSet|Integer|IO|Kernel|Keyword|List|Macro|Map|MapSet|Module|NaiveDateTime|Node|OptionParser|Path|Port|Process|Protocol|Range|Record|Regex|Registry|Set|Stream|String|StringIO|Supervisor|System|Task|Time|Tuple|URI|Version)$")), count_in_file(tuple_(m.start, a.static_name)).is_(gt(0))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Design.AliasUsage"]),
)
