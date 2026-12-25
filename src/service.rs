// SPDX-License-Identifier: Apache-2.0

//! The tonic service: upload handling, concurrency bound, and the supervisor
//! that turns a panicking parse into an `INTERNAL` status instead of a stream
//! that just stops.
//!
//! The parse itself runs on [`tokio::task::spawn_blocking`], because
//! extraction is CPU-bound (and parallelizes with rayon internally) and would
//! otherwise occupy async workers for the length of a document.
//! [`crate::parse::Sink`] carries backpressure across that boundary: the
//! outbound channel is bounded, and the blocking thread waits on it, so a
//! slow reader slows the parser rather than growing a queue behind it.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use prost::Message as _;
use tokio::sync::mpsc;
use tokio::time::Sleep;
use tokio_stream::Stream;
use tokio_stream::wrappers::ReceiverStream;
use tonic::service::InterceptorLayer;
use tonic::transport::Server;
use tonic::{Code, Request, Response, Status, Streaming};
use tower_layer::{Identity, Stack};

use crate::deadline::{CallDeadline, note_arrival};
use crate::limits::{Limits, MAX_TIME_BUDGET_SECONDS};
use crate::metrics::Metrics;
use crate::parse::{self, Outcome, Sink};
use crate::proto::v1 as pb;

/// The server every call goes through, with `window` as the HTTP/2 window of a
/// stream and of a connection.
///
/// It notes when each call arrives, which the deadlines count from. The binary
/// and the tests both start from here, so that neither can leave that out. What
/// holds for a socket belongs to the listener they bring.
pub fn server(window: u32) -> Server<Stack<InterceptorLayer<NoteArrival>, Identity>> {
    Server::builder()
        .http2_keepalive_interval(Some(Duration::from_secs(30)))
        .http2_keepalive_timeout(Some(Duration::from_secs(10)))
        .initial_stream_window_size(window)
        .initial_connection_window_size(window)
        .max_concurrent_streams(1024)
        .layer(InterceptorLayer::new(note_arrival as NoteArrival))
}

/// The type of [`note_arrival`].
pub type NoteArrival = fn(Request<()>) -> Result<Request<()>, Status>;

/// Events buffered on the outbound channel before the parser has to wait.
///
/// Small on purpose. The channel is a smoothing buffer, not a place to store
/// the document: a page of markdown can be kilobytes to megabytes, so a deep
/// queue would quietly reintroduce the whole-document buffering this service
/// exists to avoid.
const OUTBOUND_BUFFER: usize = 4;

/// How long the parser waits on a full outbound channel before giving up.
///
/// Waiting without a bound would pin a blocking-pool thread until the process
/// restarted. A reader that has taken nothing for this long loses the rest of
/// the document, and is told so: the call ends `ABORTED` rather than with a
/// clean end of stream that would pass for a complete one.
const CONSUMER_STALL: Duration = Duration::from_secs(30);

/// How long an admitted call may go without sending any upload bytes.
///
/// The call holds a parse slot while it uploads, so a client that opens a
/// stream and then sends nothing would hold the slot for its whole upload
/// budget. One that has sent nothing for this long has abandoned the call.
/// Only bytes count: a frame with an empty chunk, or with no frame at all,
/// is not progress.
const UPLOAD_STALL: Duration = Duration::from_secs(30);

/// Encoded event bytes a batch gathers before the transport gets it.
///
/// tonic packs the messages that are ready together into one HTTP/2 DATA
/// frame, and h2 (0.4.18 and later) charges every DATA frame under 256 bytes
/// against a per-connection budget that refills only as the application reads.
/// A client that falls behind on reading would otherwise get one small frame
/// per event and close the connection with GOAWAY `too_many_data_frames` after
/// about a hundred of them.
const BATCH_BYTES: usize = 256;

/// The longest a small batch waits for more events, so a sparse stream still
/// reaches the client promptly.
const BATCH_WAIT: Duration = Duration::from_millis(2);

/// The response stream: the parse's events, handed to the transport in
/// batches.
///
/// Events go out once a batch holds at least `BATCH_BYTES`, after
/// `BATCH_WAIT`, or at once when the batch holds the trailer or an error or
/// the channel has closed, so the transport writes a few full DATA frames
/// rather than one per page. A batch stops taking events once it holds
/// `BATCH_BYTES`, so it adds at most one event to what the channel already
/// buffers, and a client that stops reading still stops the parse. Dropping
/// it drops the receiver, which is how the parse learns the client has gone.
pub struct Batched {
    /// The events the parse sends.
    events: ReceiverStream<Result<pb::ParsePdfResponse, Status>>,
    /// Events taken from the channel and not yet handed to the transport.
    batch: VecDeque<Result<pb::ParsePdfResponse, Status>>,
    /// The encoded bytes of the events in `batch`.
    batch_bytes: usize,
    /// The channel has closed: nothing follows what is in `batch`.
    closed: bool,
    /// The batch is going out: every event in it is handed over before the
    /// stream gathers again.
    releasing: bool,
    /// Runs while a small batch waits for more events.
    wait: Option<Pin<Box<Sleep>>>,
}

impl Batched {
    /// Batch the events arriving on `events`.
    fn new(events: ReceiverStream<Result<pb::ParsePdfResponse, Status>>) -> Self {
        Self {
            events,
            batch: VecDeque::new(),
            batch_bytes: 0,
            closed: false,
            releasing: false,
            wait: None,
        }
    }
}

impl Stream for Batched {
    type Item = Result<pb::ParsePdfResponse, Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = &mut *self;
        if !this.releasing {
            let mut flush = false;
            while !this.closed && !flush && this.batch_bytes < BATCH_BYTES {
                match Pin::new(&mut this.events).poll_next(cx) {
                    Poll::Pending => break,
                    Poll::Ready(Some(item)) => {
                        flush = match &item {
                            Err(_) => true,
                            Ok(response) => {
                                this.batch_bytes += response.encoded_len();
                                matches!(
                                    response.event,
                                    Some(pb::parse_pdf_response::Event::Status(_))
                                )
                            }
                        };
                        this.batch.push_back(item);
                    }
                    Poll::Ready(None) => this.closed = true,
                }
            }
            if this.batch.is_empty() {
                return if this.closed {
                    Poll::Ready(None)
                } else {
                    Poll::Pending
                };
            }
            if !flush && !this.closed && this.batch_bytes < BATCH_BYTES {
                let wait = this
                    .wait
                    .get_or_insert_with(|| Box::pin(tokio::time::sleep(BATCH_WAIT)));
                if wait.as_mut().poll(cx).is_pending() {
                    return Poll::Pending;
                }
            }
            this.releasing = true;
            this.wait = None;
        }
        let item = this.batch.pop_front();
        if this.batch.is_empty() {
            this.releasing = false;
            this.batch_bytes = 0;
        }
        Poll::Ready(item)
    }
}

/// The `ai.pipestream.pdf.v1.PdfParseService` implementation.
pub struct PdfGrpc {
    /// The ceilings this server enforces.
    limits: Limits,
    /// Process counters.
    metrics: Arc<Metrics>,
    /// Bounds how many calls may parse at once, capping CPU and heap rather
    /// than shedding load: a call past the bound waits for a permit.
    parse_slots: Arc<tokio::sync::Semaphore>,
    /// How long an upload may go without a byte; [`UPLOAD_STALL`] unless a
    /// test shortened it.
    upload_stall: Duration,
    /// How long the parser waits for a reader that is taking nothing;
    /// [`CONSUMER_STALL`] unless a test shortened it.
    consumer_stall: Duration,
}

impl PdfGrpc {
    /// Build a service with the given limits and a fresh set of counters.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self::with_metrics(limits, Metrics::new())
    }

    /// Build a service sharing an existing set of counters.
    ///
    /// Tests use this to watch a parse from outside: the counters are the only
    /// honest way to ask "how far has the server actually got", which is what
    /// distinguishes a live stream from a batch that was buffered and then
    /// handed over all at once.
    #[must_use]
    pub fn with_metrics(limits: Limits, metrics: Arc<Metrics>) -> Self {
        Self {
            limits,
            metrics,
            parse_slots: Arc::new(tokio::sync::Semaphore::new(limits.max_concurrent_parses)),
            upload_stall: UPLOAD_STALL,
            consumer_stall: CONSUMER_STALL,
        }
    }

    /// Give up on an upload after `stall` without a byte, instead of
    /// [`UPLOAD_STALL`].
    ///
    /// Not a deployment setting: it exists so a test can watch a stall end
    /// without waiting half a minute for it.
    #[must_use]
    pub fn with_upload_stall(mut self, stall: Duration) -> Self {
        self.upload_stall = stall;
        self
    }

    /// Give up on a reader that takes no event for `stall`, instead of
    /// [`CONSUMER_STALL`].
    ///
    /// Not a deployment setting: it exists so a test can watch a stalled
    /// reader's call end without waiting half a minute for it.
    #[must_use]
    pub fn with_consumer_stall(mut self, stall: Duration) -> Self {
        self.consumer_stall = stall;
        self
    }

    /// The counters this service reports into.
    #[must_use]
    pub fn metrics(&self) -> Arc<Metrics> {
        Arc::clone(&self.metrics)
    }

    /// Wrap this service in its generated tonic server.
    ///
    /// tonic's decoding limit is set to twice the chunk cap, deliberately
    /// above it rather than equal to it. The two mean different things: the
    /// cap is advice, refused with an `INVALID_ARGUMENT` naming the number and
    /// saying to split the upload, while tonic's is a hard backstop against a
    /// hostile length prefix. Equal limits would make the backstop fire first
    /// for every ordinary overshoot, and the caller would get `OutOfRange` and
    /// a sentence about decoded message lengths instead of the one telling
    /// them what to do.
    #[must_use]
    pub fn into_service(self) -> pb::pdf_parse_service_server::PdfParseServiceServer<Self> {
        let backstop =
            usize::try_from(self.limits.max_chunk_bytes.saturating_mul(2)).unwrap_or(usize::MAX);
        pb::pdf_parse_service_server::PdfParseServiceServer::new(self)
            .max_decoding_message_size(backstop)
    }
}

#[tonic::async_trait]
impl pb::pdf_parse_service_server::PdfParseService for PdfGrpc {
    type ParsePdfStream = Batched;

    async fn parse_pdf(
        &self,
        request: Request<Streaming<pb::ParsePdfRequest>>,
    ) -> Result<Response<Self::ParsePdfStream>, Status> {
        let call = CallDeadline::of(&request)?;
        let mut inbound = request.into_inner();

        // Options first, so every way the request can be rejected outright is
        // resolved before the response stream opens. Once it is open, only the
        // parse can end it badly.
        let first = self
            .in_time(&call, "before its options arrived", async {
                inbound.message().await
            })
            .await?;
        let options = match first {
            Some(pb::ParsePdfRequest {
                frame: Some(pb::parse_pdf_request::Frame::Options(options)),
            }) => options,
            Some(_) => {
                return Err(Status::invalid_argument(
                    "the first frame must carry `options`",
                ));
            }
            None => {
                return Err(Status::invalid_argument(
                    "the request stream closed before sending `options`",
                ));
            }
        };

        // Admission comes before the upload is buffered, so the memory
        // ceiling (max_concurrent_parses uploads of max_document_bytes each)
        // counts every buffered upload rather than only the ones being
        // parsed. A call waiting for a slot holds nothing but what the
        // transport's flow-control window lets its client send ahead.
        let slots = Arc::clone(&self.parse_slots);
        let permit = self
            .in_time(&call, "while it waited for a parse slot", async {
                let permit = slots.acquire_owned().await;
                permit.map_err(|_| Status::unavailable("the server is shutting down"))
            })
            .await?;
        // The call's time budget starts with its slot, and the upload
        // spends it too: the slot is what the budget protects. The upload
        // has a shorter budget of its own inside it, so a client trickling
        // bytes cannot keep the slot for the whole parse budget. A caller
        // that set a shorter deadline is not waiting any longer than that.
        let admitted = Instant::now();
        let deadline = deadline_after(admitted, self.limits.max_parse_time);
        let upload_deadline = deadline.min(deadline_after(admitted, self.limits.max_upload_time));

        let bytes = self
            .in_time(
                &call,
                "while its upload was still arriving",
                self.receive(&mut inbound, deadline, upload_deadline),
            )
            .await?;

        // The call's limits: how far the document may inflate, how long the
        // call may hold its slot, and a flag the supervisor below sets when
        // nobody is listening any more. The parser checks the last two
        // between pages, so a pathological document cannot hold a slot past
        // its budget or past its caller.
        let cancel = Arc::new(AtomicBool::new(false));
        // Which of the two deadlines ends the parse is known before it starts.
        let (ends, callers) = call.or(deadline);
        let guard = self
            .limits
            .parse_guard()
            .with_deadline(ends)
            .with_cancel(Arc::clone(&cancel));

        self.metrics.parse_started();
        let metrics = Arc::clone(&self.metrics);
        let (tx, rx) = mpsc::channel(OUTBOUND_BUFFER);
        let supervisor = tx.clone();

        let consumer_stall = self.consumer_stall;
        let mut handle = tokio::task::spawn_blocking(move || {
            let sink = Sink::new(tx, consumer_stall).with_deadline(ends);
            parse::run_guarded(&bytes, &options, &metrics, &sink, &guard)
        });

        let metrics = Arc::clone(&self.metrics);
        tokio::spawn(async move {
            // A caller that hangs up mid-parse is heard here, the moment the
            // response stream is dropped, rather than at the parser's next
            // send: a document's extraction pass can run a long time between
            // two events, and the slot it holds is somebody else's.
            let joined = tokio::select! {
                joined = &mut handle => joined,
                () = supervisor.closed() => {
                    cancel.store(true, Ordering::Relaxed);
                    handle.await
                }
            };
            // A panic drops the parser's sender, and without this the stream
            // would end *successfully* with whatever had been delivered — a
            // truncated document indistinguishable from a short one. The
            // supervisor's own sender is what makes the difference reportable.
            let status = match joined {
                Ok(Outcome::Complete) => {
                    metrics.parse_succeeded();
                    None
                }
                Ok(Outcome::Abandoned) => {
                    metrics.parse_failed();
                    if call.passed() {
                        metrics.deadline_passed();
                    }
                    None
                }
                Ok(Outcome::Failed(status))
                    if status.code() == Code::DeadlineExceeded && callers =>
                {
                    metrics.parse_failed();
                    metrics.deadline_passed();
                    Some(call.exceeded("during the parse"))
                }
                Ok(Outcome::Failed(status)) => {
                    metrics.parse_failed();
                    Some(*status)
                }
                Err(join) => {
                    metrics.parse_failed();
                    Some(Status::internal(panic_detail(join)))
                }
            };
            // The slot goes back before the status is sent, not after. The
            // parser thread has returned and its buffers are gone, so nothing
            // the slot bounds is still held; and a reader that stalled the
            // parse is by definition not draining the channel, so a send that
            // came first would keep the slot for as long as that reader kept
            // its connection open.
            drop(permit);
            if let Some(status) = status {
                let _ = supervisor.send(Err(status)).await;
            }
        });

        Ok(Response::new(Batched::new(ReceiverStream::new(rx))))
    }

    async fn get_service_info(
        &self,
        _request: Request<pb::GetServiceInfoRequest>,
    ) -> Result<Response<pb::GetServiceInfoResponse>, Status> {
        Ok(Response::new(pb::GetServiceInfoResponse {
            name: "grpc-pdf-inspector".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            limits: Some(self.limits.to_proto()),
            features: vec![
                "diskless".to_owned(),
                "classification".to_owned(),
                "page-stream".to_owned(),
                "markdown".to_owned(),
                "document-projection".to_owned(),
                "health".to_owned(),
                "reflection".to_owned(),
            ],
            ui: Some(pb::UiInfo {
                title: "PDF Inspector".to_owned(),
                path: "/ui/pdf".to_owned(),
                description: "Classifies PDFs in memory and streams per-page markdown".to_owned(),
            }),
        }))
    }
}

impl PdfGrpc {
    /// Run `work` until the caller's deadline, and count the call when that
    /// comes first. `during` says what the call was doing.
    async fn in_time<T>(
        &self,
        call: &CallDeadline,
        during: &str,
        work: impl Future<Output = Result<T, Status>>,
    ) -> Result<T, Status> {
        call.bound(during, work).await.unwrap_or_else(|passed| {
            self.metrics.deadline_passed();
            Err(passed)
        })
    }

    /// Drain the request stream into one buffer, enforcing the upload cap.
    ///
    /// The buffer is unavoidable: a PDF's cross-reference table lives at the
    /// end of the file, so no page is readable until the last byte has
    /// arrived. The cap is checked as bytes land rather than at the end, so a
    /// hostile upload is cut off at the limit instead of after it.
    ///
    /// The call already holds its parse slot, so the upload is bounded in
    /// time as well: it ends at `upload_deadline`, which is never later than
    /// the call's `deadline`, and after the stall window without a byte.
    async fn receive(
        &self,
        inbound: &mut Streaming<pb::ParsePdfRequest>,
        deadline: Instant,
        upload_deadline: Instant,
    ) -> Result<Vec<u8>, Status> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut progressed = Instant::now();
        loop {
            let wait_until = upload_deadline.min(progressed + self.upload_stall);
            let next = tokio::time::timeout_at(wait_until.into(), inbound.message()).await;
            let Ok(next) = next else {
                let now = Instant::now();
                return Err(Status::deadline_exceeded(if now >= deadline {
                    "the call ran past its time budget while its upload was still arriving; \
                     raise GRPC_PDF_MAX_PARSE_SECONDS if uploads genuinely take this long"
                        .to_owned()
                } else if now >= upload_deadline {
                    format!(
                        "the upload was still arriving after its {} second budget; raise \
                         GRPC_PDF_MAX_UPLOAD_SECONDS if uploads genuinely take this long",
                        self.limits.max_upload_time.as_secs()
                    )
                } else {
                    format!(
                        "no upload bytes arrived for {:?}, so the call was abandoned",
                        self.upload_stall
                    )
                }));
            };
            let Some(request) = next? else {
                break;
            };
            let chunk = match request.frame {
                Some(pb::parse_pdf_request::Frame::Chunk(chunk)) => chunk,
                Some(pb::parse_pdf_request::Frame::Options(_)) => {
                    return Err(Status::invalid_argument(
                        "`options` may only be sent once, as the first frame",
                    ));
                }
                // An empty frame carries nothing and means nothing; skip it
                // rather than treat it as the end of the upload.
                None => continue,
            };
            // Nor does an empty chunk, and neither counts as progress: only
            // bytes put off the stall.
            if chunk.is_empty() {
                continue;
            }
            if chunk.len() as u64 > self.limits.max_chunk_bytes {
                return Err(Status::invalid_argument(format!(
                    "chunk of {} bytes exceeds the {} byte frame limit; split the upload into \
                     more, smaller chunks",
                    chunk.len(),
                    self.limits.max_chunk_bytes
                )));
            }
            if bytes.len() as u64 + chunk.len() as u64 > self.limits.max_document_bytes {
                self.metrics.uploaded(bytes.len() as u64);
                return Err(Status::resource_exhausted(format!(
                    "the upload passed its {} byte limit; raise GRPC_PDF_MAX_BYTES if the \
                     document is genuinely this large",
                    self.limits.max_document_bytes
                )));
            }
            bytes.extend_from_slice(&chunk);
            progressed = Instant::now();
        }
        self.metrics.uploaded(bytes.len() as u64);
        if bytes.is_empty() {
            return Err(Status::invalid_argument("the upload was empty"));
        }
        Ok(bytes)
    }
}

/// `start` plus `budget`, or plus [`MAX_TIME_BUDGET_SECONDS`] for a budget
/// too long for an `Instant` to hold.
///
/// [`Limits::from_env`] refuses such a budget, but `Limits` is plain data
/// and can be built without it; a call must not panic because of that.
fn deadline_after(start: Instant, budget: Duration) -> Instant {
    start
        .checked_add(budget)
        .unwrap_or_else(|| start + Duration::from_secs(MAX_TIME_BUDGET_SECONDS))
}

/// Render a `JoinError` into something worth putting on the wire.
fn panic_detail(join: tokio::task::JoinError) -> String {
    if !join.is_panic() {
        return "the parse task was cancelled".to_owned();
    }
    let payload = join.into_panic();
    let detail = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned());
    format!("the parser panicked, which is a bug in grpc-pdf-inspector: {detail}")
}
