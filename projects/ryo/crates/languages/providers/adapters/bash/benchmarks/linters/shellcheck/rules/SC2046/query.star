load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    cs = field("argument", "command-substitution")
    return select.ast("command").has(cs).emit(cs)

def arm1():
    t = select.ast("test-command")
    cs = contains("command-substitution")
    return t.has(cs).no(ancestor("test-command")).has(t.static_name.is_("[")).emit(cs)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2046"]),
)
