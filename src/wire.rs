// SPDX-License-Identifier: Apache-2.0

//! The library's answers as the wire spells them.

use pdf_inspector::{OcrRecommendationReason, PdfType};

use crate::proto::v1 as pb;

/// Map one reason the walk stopped short onto the wire enum.
pub(crate) fn walk_truncation(why: pdf_inspector::types::WalkTruncation) -> pb::WalkTruncation {
    use pdf_inspector::types::WalkTruncation;
    match why {
        WalkTruncation::OperatorCap => pb::WalkTruncation::OperatorCap,
        WalkTruncation::UnparsedContent => pb::WalkTruncation::UnparsedContent,
        WalkTruncation::FormBudget => pb::WalkTruncation::FormBudget,
        WalkTruncation::FormDepth => pb::WalkTruncation::FormDepth,
        WalkTruncation::XObjectUnreadable => pb::WalkTruncation::XobjectUnreadable,
    }
}

/// Map the library's PDF type onto the wire enum.
pub(crate) fn pdf_type(pdf_type: PdfType) -> pb::PdfType {
    match pdf_type {
        PdfType::TextBased => pb::PdfType::TextBased,
        PdfType::Scanned => pb::PdfType::Scanned,
        PdfType::ImageBased => pb::PdfType::ImageBased,
        PdfType::Mixed => pb::PdfType::Mixed,
    }
}

/// Map one of detection's reasons for recommending OCR onto the wire enum.
pub(crate) fn ocr_recommendation_reason(
    reason: OcrRecommendationReason,
) -> pb::OcrRecommendationReason {
    match reason {
        OcrRecommendationReason::ScannedPages => pb::OcrRecommendationReason::ScannedPages,
        OcrRecommendationReason::ScanOcrLayer => pb::OcrRecommendationReason::ScanOcrLayer,
        OcrRecommendationReason::TextOverPageImage => {
            pb::OcrRecommendationReason::TextOverPageImage
        }
        OcrRecommendationReason::DenseLayout => pb::OcrRecommendationReason::DenseLayout,
    }
}

/// Map one library OCR reason string onto the wire enum.
///
/// The library's reasons are strings so it can grow new ones; an unknown
/// reason maps to `UNSPECIFIED` rather than failing the call, and a client
/// that needs the new value upgrades its schema.
pub(crate) fn ocr_reason(reason: &str) -> pb::OcrReason {
    match reason {
        pdf_inspector::OCR_REASON_NO_TEXT => pb::OcrReason::NoText,
        pdf_inspector::OCR_REASON_SCANNED => pb::OcrReason::Scanned,
        pdf_inspector::OCR_REASON_SUSPECTED_GARBLED_TEXT => pb::OcrReason::SuspectedGarbled,
        pdf_inspector::OCR_REASON_VECTOR_TEXT => pb::OcrReason::VectorText,
        pdf_inspector::OCR_REASON_UNREADABLE_CONTENT => pb::OcrReason::UnreadableContent,
        _ => pb::OcrReason::Unspecified,
    }
}

/// Map the library's layout analysis onto the wire message.
pub(crate) fn layout_proto(complexity: &pdf_inspector::LayoutComplexity) -> pb::LayoutComplexity {
    pb::LayoutComplexity {
        is_complex: complexity.is_complex,
        pages_with_tables: complexity.pages_with_tables.clone(),
        pages_with_columns: complexity.pages_with_columns.clone(),
    }
}
