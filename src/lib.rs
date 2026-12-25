// SPDX-License-Identifier: Apache-2.0

//! A gRPC server that classifies PDFs in memory and streams per-page
//! markdown back.
//!
//! Design rules:
//!
//! - **Classification is the product's front door.** A PDF is either cheap
//!   to read (real text layer) or expensive (scanned pages that need OCR),
//!   and `info` answers that in tens of milliseconds, before a single page
//!   is extracted. Callers route on it: fast local markdown here, heavy OCR
//!   elsewhere — this server never OCRs.
//! - **Nothing touches disk.** The upload lives in one `Vec<u8>` and every
//!   library call is the `*_mem` entry point; the container runs read-only.
//! - **The stream is the product.** `info` goes out the moment detection
//!   returns, each `page` goes out as that page's markdown is rendered
//!   (extraction itself reads the selected pages in one pass first), and
//!   `status` is a trailer of counts, never the payload.
//! - **Hostile input is the normal case.** Every call into the parser is
//!   wrapped in [`std::panic::catch_unwind`] (lopdf can panic on malformed
//!   input) and runs on [`tokio::task::spawn_blocking`] (extraction is
//!   CPU-bound and parallelizes internally with rayon). A panic becomes an
//!   `INTERNAL` status, never a wedged stream. Every call also runs under a
//!   [`pdf_inspector::ParseGuard`]: streams decode within the configured
//!   limits, and the parse stops at a deadline or when its caller leaves.

pub mod deadline;
pub mod document_fold;
pub mod emphasis;
pub mod frame;
pub mod furniture;
pub mod idle_trim;
pub mod limits;
pub mod literal;
pub mod logging;
pub mod metadata;
pub mod metrics;
pub mod page_runs;
pub mod parse;
pub mod proto;
pub mod rendered_table;
pub mod service;
mod sink;
pub mod spans;
pub mod structure;
pub mod table_evidence;
pub mod table_finder;
pub mod table_grid;
pub mod tables;
mod wire;

pub use limits::{InvalidLimit, Limits};
pub use metrics::Metrics;
pub use service::PdfGrpc;

/// Version of this server, reported by `GetServiceInfo` and attached to
/// every Document item's `CollectorSource`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use parser_version::{PARSER, PARSER_CRATE, PARSER_VERSION};

mod parser_version;

/// Value of `CollectorSource.collector` on every Document item this
/// service produces.
pub const COLLECTOR: &str = "pdf";
