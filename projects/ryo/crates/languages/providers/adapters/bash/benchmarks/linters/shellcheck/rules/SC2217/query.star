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
    redir = field("redirect", "file-redirect")
    return select.ast("redirected-statement").has(
        field("body", "command").has(field("name", "command-name").has(child("word", static_name = NO_STDIN_CMDS))),
        redir.has(child("lt")),
    ).emit(redir)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2217"]),
)
