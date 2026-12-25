// SPDX-License-Identifier: Apache-2.0

//! The real server gives its memory back: a second or two after large documents
//! most of what they needed is handed back, and it still serves. Without the idle
//! trim glibc keeps the freed heap for the process's next allocation.

#![cfg(all(target_os = "linux", target_env = "gnu"))]

mod common;

use std::io::{BufRead as _, BufReader};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::time::{Duration, Instant};

use grpc_pdf_inspector::proto::v1 as pb;
use grpc_pdf_inspector::proto::v1::pdf_parse_service_client::PdfParseServiceClient;
use tonic::transport::Channel;

/// The running server, stopped when the test ends in any way.
struct Server {
    /// The process.
    child: Child,
    /// Its standard error, kept open because it still writes there.
    _said: BufReader<ChildStderr>,
}

/// An address whose port was free a moment ago.
fn free_address() -> String {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .to_string()
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    /// Start the binary and wait until it says that it listens.
    fn start(addr: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_grpc-pdf-inspector"))
            .env("GRPC_PDF_ADDR", addr)
            .env_remove("MALLOC_ARENA_MAX")
            .env_remove("MALLOC_TRIM_THRESHOLD_")
            .env_remove("LD_PRELOAD")
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("run the server binary");
        let mut line = String::new();
        let mut said = BufReader::new(child.stderr.take().expect("its standard error"));
        said.read_line(&mut line).expect("its first line");
        let server = Self { child, _said: said };
        assert!(line.contains("listening"), "{line}");
        server
    }

    /// A value of `/proc/<pid>/status`, which are all in KiB, in MiB.
    fn mebibytes(&self, name: &str) -> u64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id()))
            .expect("the server still runs");
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
            .unwrap_or_else(|| panic!("no {name} in {status}"));
        let kib: u64 = value
            .trim()
            .trim_end_matches(" kB")
            .parse()
            .expect("a number of KiB");
        kib / 1024
    }

    /// What the server holds for itself, in memory or swapped out.
    fn held(&self) -> u64 {
        self.mebibytes("RssAnon") + self.mebibytes("VmSwap")
    }
}

/// Parse `pdf` with everything the service can say about it, and count the
/// pages.
async fn parse(client: &mut PdfParseServiceClient<Channel>, pdf: &[u8]) -> usize {
    let options = pb::PdfOptions {
        emit_document: true,
        emit_metadata: true,
        ..Default::default()
    };
    let frames = [
        pb::parse_pdf_request::Frame::Options(options),
        pb::parse_pdf_request::Frame::Chunk(pdf.to_vec()),
    ]
    .map(|frame| pb::ParsePdfRequest { frame: Some(frame) });
    let mut stream = client
        .parse_pdf(tokio_stream::iter(frames))
        .await
        .expect("the call starts")
        .into_inner();
    let mut pages = 0;
    while let Some(response) = stream.message().await.expect("the document parses") {
        pages += usize::from(matches!(
            response.event,
            Some(pb::parse_pdf_response::Event::Page(_))
        ));
    }
    pages
}

/// The line is what this test and every script wait for.
#[test]
fn the_server_takes_connections_once_it_says_that_it_listens() {
    for _ in 0..40 {
        let addr = free_address();
        let _server = Server::start(&addr);
        std::net::TcpStream::connect(&addr).expect("connect right after the line");
    }
}

#[tokio::test]
async fn the_memory_goes_back_once_the_server_is_idle() {
    let addr = free_address();
    let server = Server::start(&addr);
    let channel = Channel::from_shared(format!("http://{addr}"))
        .expect("an address")
        .connect()
        .await
        .expect("connect to the server");
    let mut client = PdfParseServiceClient::new(channel).max_decoding_message_size(usize::MAX);

    // The first call pays for what the process sets up once.
    let small = common::text_pdf(1, 50, "small");
    assert_eq!(parse(&mut client, &small).await, 1);
    let before = server.held();
    let resident = server.mebibytes("VmRSS");

    const PAGES: u32 = 400;
    let big = common::text_pdf(PAGES, 2_000, "big");
    // Side by side, so that several heaps are in use.
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let (mut client, big) = (client.clone(), big.clone());
        calls.spawn(async move { parse(&mut client, &big).await });
    }
    while let Some(pages) = calls.join_next().await {
        assert_eq!(pages.expect("the call"), PAGES as usize);
    }
    // The peak, which stays what it was even when a machine is so slow that
    // memory went back before this line.
    let took = server
        .mebibytes("VmHWM")
        .checked_sub(resident)
        .expect("more than before the documents");
    assert!(took > 40, "{took} MiB more tests little");

    // Not all of it: glibc keeps the unused end of each thread's heap.
    let limit = before + took / 2;
    let give_up = Instant::now() + Duration::from_secs(30);
    let mut after = server.held();
    while after > limit && Instant::now() < give_up {
        tokio::time::sleep(Duration::from_millis(100)).await;
        after = server.held();
    }
    println!("{before} MiB before, up to {took} MiB more, {after} MiB when idle");
    assert!(
        after <= limit,
        "{before} MiB before the documents, up to {took} MiB more with them, {after} MiB when idle"
    );
    assert_eq!(parse(&mut client, &small).await, 1, "it still serves");
}
