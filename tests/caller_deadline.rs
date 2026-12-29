// SPDX-License-Identifier: Apache-2.0

//! A call ends at the deadline that its caller set on it, whatever it is doing
//! then, and says so.

mod common;

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use grpc_pdf_inspector::proto::v1 as pb;
use grpc_pdf_inspector::proto::v1::pdf_parse_service_client::PdfParseServiceClient;
use grpc_pdf_inspector::service::{PdfGrpc, server};
use grpc_pdf_inspector::{Limits, Metrics};
use hyper_util::rt::{TokioExecutor, TokioIo};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::server::TcpIncoming;
use tonic::{Code, Request, Status};

const PAGES: u32 = 300;

/// A connection that leaves a call's deadline to the server.
///
/// tonic's channel runs a timer of its own for `grpc-timeout` until the
/// response opens, and which of the two ends first is a race the server cannot
/// win every time.
#[derive(Clone)]
struct Untimed(hyper::client::conn::http2::SendRequest<tonic::body::Body>);

impl tower_service::Service<hyper::Request<tonic::body::Body>> for Untimed {
    type Response = hyper::Response<hyper::body::Incoming>;
    type Error = hyper::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.0.poll_ready(cx)
    }

    fn call(&mut self, request: hyper::Request<tonic::body::Body>) -> Self::Future {
        Box::pin(self.0.send_request(request))
    }
}

struct Harness {
    client: PdfParseServiceClient<Untimed>,
    metrics: Arc<Metrics>,
}

async fn start(limits: Limits) -> Harness {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("an address");
    // As the binary does.
    let incoming = TcpIncoming::from(listener).with_nodelay(Some(true));
    let metrics = Metrics::new();
    let service = PdfGrpc::with_metrics(limits, Arc::clone(&metrics)).into_service();
    tokio::spawn(
        server(65_535)
            .add_service(service)
            .serve_with_incoming(incoming),
    );
    Harness {
        client: connect(addr).await,
        metrics,
    }
}

async fn connect(addr: SocketAddr) -> PdfParseServiceClient<Untimed> {
    let socket = tokio::net::TcpStream::connect(addr).await.expect("connect");
    // Otherwise the end of every window waits for an acknowledgement that the
    // other side may hold back for 40 ms, and an upload takes 3 s, not 3 ms.
    socket.set_nodelay(true).expect("TCP_NODELAY");
    let (sender, connection) = hyper::client::conn::http2::Builder::new(TokioExecutor::new())
        // The default would take a whole document from a reader that stopped.
        .initial_stream_window_size(65_535)
        .initial_connection_window_size(65_535)
        .handshake(TokioIo::new(socket))
        .await
        .expect("handshake");
    tokio::spawn(connection);
    let origin = format!("http://{addr}").parse().expect("an address");
    PdfParseServiceClient::with_origin(Untimed(sender), origin)
}

fn options() -> pb::ParsePdfRequest {
    pb::ParsePdfRequest {
        frame: Some(pb::parse_pdf_request::Frame::Options(
            pb::PdfOptions::default(),
        )),
    }
}

fn chunk(bytes: &[u8]) -> pb::ParsePdfRequest {
    pb::ParsePdfRequest {
        frame: Some(pb::parse_pdf_request::Frame::Chunk(bytes.to_vec())),
    }
}

/// What a finished call says: when its response opened, how many pages came
/// and how it ended.
struct Ended {
    opened: Duration,
    total: Duration,
    pages: usize,
    outcome: Result<(), Status>,
}

/// Send `frames` in a call with `timeout`. The upload stays open afterwards
/// unless `finished`.
async fn call(
    harness: &Harness,
    frames: Vec<pb::ParsePdfRequest>,
    finished: bool,
    timeout: Option<&str>,
) -> Ended {
    let (sender, outbound) = mpsc::channel(frames.len().max(1));
    for frame in frames {
        sender.try_send(frame).expect("room for every frame");
    }
    let hold_open = (!finished).then_some(sender);
    let mut request = Request::new(ReceiverStream::new(outbound));
    if let Some(timeout) = timeout {
        let value = timeout.parse().expect("a header value");
        request.metadata_mut().insert("grpc-timeout", value);
    }
    let started = Instant::now();
    let mut client = harness.client.clone();
    let mut ended = Ended {
        opened: Duration::ZERO,
        total: Duration::ZERO,
        pages: 0,
        outcome: Ok(()),
    };
    ended.outcome = async {
        let mut stream = client.parse_pdf(request).await?.into_inner();
        ended.opened = started.elapsed();
        while let Some(response) = stream.message().await? {
            if let Some(pb::parse_pdf_response::Event::Page(_)) = response.event {
                ended.pages += 1;
            }
        }
        Ok(())
    }
    .await;
    ended.total = started.elapsed();
    drop(hold_open);
    ended
}

/// The call was ended by its caller's deadline, `during` something.
fn assert_passed(ended: &Ended, during: &str) {
    let status = ended.outcome.as_ref().expect_err("the deadline had passed");
    assert_eq!(status.code(), Code::DeadlineExceeded, "{status:?}");
    assert_eq!(
        status.message(),
        format!("the call's deadline passed {during}")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_parse_ends_at_its_callers_deadline() {
    let harness = start(Limits::default()).await;
    let pdf = common::text_pdf(PAGES, 300, "caller-marker");
    let frames = vec![options(), chunk(&pdf)];
    let whole = call(&harness, frames.clone(), true, None).await;
    whole.outcome.expect("the document parses");
    assert_eq!(whole.pages, PAGES as usize);
    assert_eq!(harness.metrics.snapshot().caller_deadlines_passed, 0);

    // How long the upload and the parse take changes from call to call on a busy
    // machine, so the time given follows what the last call did until it ends
    // between the two. It never settles on a time that an earlier, slower call
    // suggested.
    let mut timeout = whole.opened + (whole.total - whole.opened) / 3;
    let mut cut = None;
    for _ in 0..200 {
        let header = format!("{}u", timeout.as_micros());
        let ended = call(&harness, frames.clone(), true, Some(&header)).await;
        match &ended.outcome {
            Ok(()) => timeout = timeout * 9 / 10,
            Err(status) if status.message().ends_with("during the parse") => {
                cut = Some(ended);
                break;
            }
            Err(_) => timeout = timeout * 21 / 20,
        }
    }
    let cut = cut.expect("a call is cut off");
    assert_passed(&cut, "during the parse");
    assert!(cut.pages < PAGES as usize, "every page came");
    let counted = harness.metrics.snapshot();
    assert_eq!(counted.parses_failed, 1, "{counted}");
    assert!(counted.caller_deadlines_passed >= 1, "{counted}");
}

#[tokio::test]
async fn a_call_ends_at_its_callers_deadline_before_the_parse_too() {
    let harness = start(Limits {
        max_concurrent_parses: 1,
        ..Limits::default()
    })
    .await;
    let nothing = call(&harness, vec![], false, Some("200m")).await;
    assert_passed(&nothing, "before its options arrived");
    let half = call(
        &harness,
        vec![options(), chunk(b"%PDF")],
        false,
        Some("200m"),
    )
    .await;
    assert_passed(&half, "while its upload was still arriving");
    assert_eq!(harness.metrics.snapshot().caller_deadlines_passed, 2);

    // The slot of that call is free again, and one that waits for a slot does
    // not wait for longer than its caller.
    let pdf = common::text_pdf(2, 20, "slot-marker");
    let whole = call(&harness, vec![options(), chunk(&pdf)], true, Some("1M")).await;
    whole.outcome.expect("a slot is free");
    let holder = call(&harness, vec![options(), chunk(b"%PDF")], false, Some("5S"));
    let waiter = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        call(&harness, vec![options(), chunk(&pdf)], true, Some("200m")).await
    };
    let waited = tokio::select! {
        waited = waiter => waited,
        _ = holder => panic!("the slot was to be held for five seconds"),
    };
    assert_passed(&waited, "while it waited for a parse slot");
}

#[tokio::test]
async fn the_servers_own_shorter_limit_keeps_its_name() {
    let harness = start(Limits {
        max_parse_time: Duration::from_nanos(1),
        ..Limits::default()
    })
    .await;
    let pdf = common::text_pdf(2, 20, "budget-marker");
    let ended = call(&harness, vec![options(), chunk(&pdf)], true, Some("1M")).await;
    let status = ended.outcome.expect_err("no call fits into a nanosecond");
    assert_eq!(status.code(), Code::DeadlineExceeded, "{status:?}");
    assert!(
        status.message().contains("GRPC_PDF_MAX_PARSE_SECONDS"),
        "{status:?}"
    );
    assert_eq!(harness.metrics.snapshot().caller_deadlines_passed, 0);
}

#[tokio::test]
async fn a_timeout_that_is_none_is_refused() {
    let harness = start(Limits::default()).await;
    let ended = call(&harness, vec![options()], true, Some("5 minutes")).await;
    let status = ended.outcome.expect_err("not a gRPC timeout");
    assert_eq!(status.code(), Code::InvalidArgument, "{status:?}");
    assert!(status.message().contains("grpc-timeout"), "{status:?}");
}

/// Read to the first page.
async fn until_a_page(stream: &mut tonic::Streaming<pb::ParsePdfResponse>) -> Result<(), Status> {
    while let Some(response) = stream.message().await? {
        if let Some(pb::parse_pdf_response::Event::Page(_)) = response.event {
            return Ok(());
        }
    }
    panic!("no page came");
}

/// The parser waits for a reader that has stopped, but no longer than the
/// caller does. The slot is free then, and the reader finds the reason.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reader_that_stopped_holds_the_slot_no_longer_than_its_deadline() {
    let harness = start(Limits {
        max_concurrent_parses: 1,
        ..Limits::default()
    })
    .await;
    let large = common::text_pdf(600, 600, "stopped-marker");
    // The time to the first page says how long the parser needs here before it
    // has something to wait with.
    let started = Instant::now();
    let request = Request::new(tokio_stream::iter(vec![options(), chunk(&large)]));
    let mut measured = harness.client.clone().parse_pdf(request).await;
    until_a_page(measured.as_mut().expect("the parse starts").get_mut())
        .await
        .expect("a page");
    let mut timeout = started.elapsed() * 2 + Duration::from_secs(1);
    drop(measured);

    // On a busy machine that may not be enough for the first page. Then the
    // call has not come to what is tested here, and gets twice the time.
    let mut too_short = 0;
    let (started, mut stream) = loop {
        let mut request = Request::new(tokio_stream::iter(vec![options(), chunk(&large)]));
        let header = format!("{}m", timeout.as_millis());
        let header = header.parse().expect("a header value");
        request.metadata_mut().insert("grpc-timeout", header);
        let started = Instant::now();
        let page = async {
            let response = harness.client.clone().parse_pdf(request).await?;
            let mut stream = response.into_inner();
            until_a_page(&mut stream).await.map(|()| stream)
        };
        match page.await {
            Ok(stream) => break (started, stream),
            Err(status) => {
                assert_eq!(status.code(), Code::DeadlineExceeded, "{status:?}");
                too_short += 1;
                assert!(too_short < 5, "no page came within {timeout:?}");
                timeout *= 2;
            }
        }
    };

    // Without a deadline of its own: it waits for the slot.
    let pdf = common::text_pdf(2, 20, "next-marker");
    let next = call(&harness, vec![options(), chunk(&pdf)], true, None).await;
    next.outcome.expect("the slot is free");
    let held = started.elapsed();
    let most = timeout + Duration::from_secs(15);
    assert!(held < most, "held {held:?}, deadline {timeout:?}");
    let counted = harness.metrics.snapshot();
    assert_eq!(counted.caller_deadlines_passed, 1 + too_short, "{counted}");
    assert_eq!(counted.parses_succeeded, 1, "{counted}");

    let status = loop {
        match stream.message().await {
            Ok(Some(_)) => {}
            Ok(None) => panic!("the stream ended as if it were whole"),
            Err(status) => break status,
        }
    };
    assert_eq!(status.code(), Code::DeadlineExceeded, "{status:?}");
    assert_eq!(
        status.message(),
        "the call's deadline passed during the parse"
    );
}
