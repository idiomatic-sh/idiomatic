//! Connection wrapper opening `CheckSessionLineConnection` at the `query report` edge boundary.
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use std::io::{Result as IoResult, Write};

/// Opened edge connections for `query report`.
#[derive(Clone, Debug)]
pub(crate) struct QueryReportConnections {
    /// Opened bounded `CHECK_SESSION live` buffer connection.
    session_line: SessionLineConnection,
}

/// Opens the `query report` edge connections.
#[must_use = "pass QueryReportConnections into report composition"]
pub(crate) fn connect() -> QueryReportConnections {
    QueryReportConnections {
        session_line: SessionLineConnection::open(),
    }
}

impl QueryReportConnections {
    /// Consumes these connections and returns the opened `CHECK_SESSION live` handle.
    #[must_use = "share the connection with the session report sink and writer"]
    pub(crate) fn into_session_line(self) -> SessionLineConnection {
        self.session_line
    }
}

/// Opaque shareable connection to a bounded `CHECK_SESSION live` tally buffer.
#[derive(Clone, Debug)]
pub(crate) struct SessionLineConnection(CheckSessionLineConnection);

impl SessionLineConnection {
    /// Opens a fresh bounded `CHECK_SESSION live` buffer connection.
    #[must_use = "share the connection with the session report sink and writer"]
    fn open() -> Self {
        Self(CheckSessionLineConnection::new())
    }

    /// Returns a clone of the underlying connection handle for composition.
    #[must_use = "pass the cloned handle into ryo_query::outbound::session_report::factory::check_session_line"]
    pub(crate) fn inner(&self) -> CheckSessionLineConnection {
        self.0.clone()
    }

    /// Formats the recorded `CHECK_SESSION live` summary lines into `writer`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub(super) fn write<W>(&self, writer: &mut W) -> IoResult<()>
    where
        W: Write,
    {
        self.0.write(writer)
    }
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
