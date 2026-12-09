# idiomatic-sh-ryo-query

Runs RyoQL query requests (`QueryUseCase`) and tabular `query run` evaluations (`RowsUseCase`) over repository corpora using the pure in-memory `ryo_engine` and explicit outbound ports (`corpus`, `cache`, `kept_run`, `scheduler`, `path_globs`, `memory`, `session_report`, `load`, `refusal`, `query_headings`).
