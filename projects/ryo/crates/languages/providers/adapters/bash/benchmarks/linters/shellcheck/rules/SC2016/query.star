load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("raw-string").has(child("raw-string-lex", matches = r"(\$[A-Za-z_@*#?!0-9{(]|`[^`]+`)")).no(ancestor("command", static_name = ["awk", "gawk", "mawk", "nawk", "sed", "perl", "jq", "envsubst", "sh", "bash", "dash", "ksh", "zsh", "eval", "trap", "alias", "su", "ssh", "find", "xargs", "watch", "git", "grep", "egrep", "fgrep", "rg", "sqlite3", "psql", "mysql", "python", "python3", "ruby", "node"])),
    suppress = suppress(["SC2016"]),
)
