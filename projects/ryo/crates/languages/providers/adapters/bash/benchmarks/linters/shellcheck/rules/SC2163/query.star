load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    d = select.ast("declaration-command")
    return d.has(child("simple-expansion")).has(d.static_name.is_(["export", "readonly"]))

def arm1():
    d = select.ast("declaration-command")
    return d.has(child("string").has(child("simple-expansion").first(), child("simple-expansion").last())).has(d.static_name.is_(["export", "readonly"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2163"]),
)
