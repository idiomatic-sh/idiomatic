load("bash/shellcheck/shellcheck-directives.star", "suppress")

NO_STDIN_CMDS = [
    "echo",
    "true",
    "false",
    "cd",
    "rm",
    "mv",
    "cp",
    "mkdir",
    "rmdir",
    "chmod",
    "chown",
    "touch",
    "sleep",
    "kill",
    "ls",
    "pwd",
    "basename",
    "dirname",
    "printf",
]

def arm0():
    c = child("command")
    return select.ast("pipeline").has(
        c.has(field("name", "command-name").has(child("word", static_name = NO_STDIN_CMDS)), prior(["pipe", "pipe-amp"]))
    ).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2216"]),
)
