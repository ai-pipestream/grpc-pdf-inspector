// SPDX-License-Identifier: Apache-2.0

//! The way from the parser's thread to the response stream.

use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tonic::Status;

use crate::parse::{Abort, out_of_time};
use crate::proto::v1 as pb;

/// The outbound half of a response stream, usable from a blocking thread.
///
/// Backpressure lives here. The fast path is a non-blocking `try_send`; only a
/// consumer that is genuinely behind reaches the waiting path, and that wait
/// is bounded, because a client that has stopped reading altogether would
/// otherwise pin a blocking-pool thread forever. A wait that runs out fails
/// the call with `ABORTED`, or as the guard would when the call's deadline comes
/// first; only a reader that hung up ends it in silence.
pub struct Sink {
    /// The channel feeding the tonic response stream.
    tx: mpsc::Sender<Result<pb::ParsePdfResponse, Status>>,
    /// How long to wait on a full channel before giving the call up.
    stall: Duration,
    /// When the call is over, however long it has waited.
    deadline: Option<Instant>,
}

impl Sink {
    /// Wrap a response channel.
    #[must_use]
    pub fn new(tx: mpsc::Sender<Result<pb::ParsePdfResponse, Status>>, stall: Duration) -> Self {
        Self {
            tx,
            stall,
            deadline: None,
        }
    }

    /// Wait for a reader until `deadline` at the longest.
    #[must_use]
    pub fn with_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }

    /// Put one event on the wire, waiting for the client if the channel is
    /// full.
    pub(crate) fn send(&self, event: pb::parse_pdf_response::Event) -> Result<(), Abort> {
        let message = Ok(pb::ParsePdfResponse { event: Some(event) });
        let message = match self.tx.try_send(message) {
            Ok(()) => return Ok(()),
            Err(mpsc::error::TrySendError::Closed(_)) => return Err(Abort::Gone),
            Err(mpsc::error::TrySendError::Full(message)) => message,
        };
        // Inside `spawn_blocking` there is always a runtime handle. Without
        // one there is no way to wait for the reader, and saying nothing
        // would end the stream as if it were complete, so the call fails.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return Err(Status::internal(
                "the response channel is full and there is no runtime to wait for the reader on,                  which is a bug in grpc-pdf-inspector",
            )
            .into());
        };
        let left = self
            .deadline
            .map(|at| at.saturating_duration_since(Instant::now()));
        let wait = left.map_or(self.stall, |left| left.min(self.stall));
        match runtime.block_on(self.tx.send_timeout(message, wait)) {
            Ok(()) => Ok(()),
            // The reader hung up. Nobody is left to tell, and silence is the
            // right answer to nobody.
            Err(mpsc::error::SendTimeoutError::Closed(_)) => Err(Abort::Gone),
            // The reader is still connected and has taken nothing for that
            // long. It may be back-pressured by its own consumer, and a stream
            // that ended here without a word would read to it as a complete
            // document. It finds the status when it reads again.
            Err(mpsc::error::SendTimeoutError::Timeout(_)) if wait < self.stall => {
                Err(out_of_time().into())
            }
            Err(mpsc::error::SendTimeoutError::Timeout(_)) => Err(Status::aborted(format!(
                "the reader took no event for {:?}, so the parse was stopped with pages                  undelivered; the events already sent are valid but the document is incomplete",
                self.stall
            ))
            .into()),
        }
    }
}
