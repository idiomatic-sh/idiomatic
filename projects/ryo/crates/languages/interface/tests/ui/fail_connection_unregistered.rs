//! A caller cannot turn an arbitrary pair of workers into a registered connection.
use ryo_language::connection::types::{LanguageConnection, Registration};

fn forge<W, P>(view: Registration<W, P>) -> LanguageConnection<W, P> {
    LanguageConnection(view)
}

fn main() {}
