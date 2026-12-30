//! File upload rules: allowlist, magic-byte detection, structural checks,
//! filename sanitization, and the file lifecycle state machine.

use std::io::Read;

use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};

/// 15 MiB, matching the database CHECK constraint.
pub const MAX_FILE_BYTES: u64 = 15 * 1024 * 1024;
pub const PDF_CONTENT_TYPE: &str = "application/pdf";
pub const JPEG_CONTENT_TYPE: &str = "image/jpeg";
pub const PNG_CONTENT_TYPE: &str = "image/png";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentCategory {
    Receipt,
    WarrantyCard,
    Manual,
    OtherSafe,
}

impl DocumentCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Receipt => "receipt",
            Self::WarrantyCard => "warranty_card",
            Self::Manual => "manual",
            Self::OtherSafe => "other_safe",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "receipt" => Some(Self::Receipt),
            "warranty_card" => Some(Self::WarrantyCard),
            "manual" => Some(Self::Manual),
            "other_safe" => Some(Self::OtherSafe),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    PendingUpload,
    Quarantined,
    Scanning,
    Available,
    Rejected,
    Failed,
    Deleting,
    Deleted,
}

impl FileStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PendingUpload => "pending_upload",
            Self::Quarantined => "quarantined",
            Self::Scanning => "scanning",
            Self::Available => "available",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
            Self::Deleting => "deleting",
            Self::Deleted => "deleted",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending_upload" => Some(Self::PendingUpload),
            "quarantined" => Some(Self::Quarantined),
            "scanning" => Some(Self::Scanning),
            "available" => Some(Self::Available),
            "rejected" => Some(Self::Rejected),
            "failed" => Some(Self::Failed),
            "deleting" => Some(Self::Deleting),
            "deleted" => Some(Self::Deleted),
            _ => None,
        }
    }

    /// Only a fully verified and scanned file may be downloaded.
    pub fn is_downloadable(self) -> bool {
        matches!(self, Self::Available)
    }

    /// True while an object may still exist and consume quota/storage.
    pub fn may_have_object(self) -> bool {
        !matches!(self, Self::Deleted)
    }
}

/// Allowed state transitions for `file_objects.status`.
///
/// Scanning is fail-closed: `scanning` can only move to `available` after an
/// explicit clean verdict. Deletion can interrupt any pre-available state.
pub fn can_transition(from: FileStatus, to: FileStatus) -> bool {
    use FileStatus::*;
    matches!(
        (from, to),
        (PendingUpload, Quarantined | Scanning | Rejected | Deleting)
            | (Quarantined, Scanning | Rejected | Deleting)
            | (Scanning, Available | Rejected | Failed | Deleting)
            // `Available` again only when a missing clean object is found again.
            | (Failed, Scanning | Available | Deleting)
            | (Available, Deleting | Failed)
            | (Rejected, Deleting)
            | (Deleting, Deleted)
    )
}

/// Detect the real content type from magic bytes. The client-supplied MIME type
/// and filename extension are never trusted.
pub fn detect_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        Some(PDF_CONTENT_TYPE)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(JPEG_CONTENT_TYPE)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(PNG_CONTENT_TYPE)
    } else {
        None
    }
}

/// Outcome of the built-in structural and EICAR check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinVerdict {
    Clean,
    MalwareDetected(&'static str),
    ContentInvalid(&'static str),
}

const EICAR_MARKER: &[u8] = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE";
const PDF_ACTIVE_TOKENS: &[&[u8]] = &[
    b"/JavaScript",
    b"/Launch",
    b"/EmbeddedFile",
    b"/RichMedia",
    b"/XFA",
];

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `/JS` counts only when a script follows it: a string, a stream or a reference.
/// The three bytes alone turn up by chance in most large compressed PDFs.
fn contains_pdf_script(bytes: &[u8]) -> bool {
    bytes.windows(3).enumerate().any(|(index, window)| {
        if window != b"/JS" {
            return false;
        }
        let rest = &bytes[index + 3..];
        let value = rest.trim_ascii_start();
        match value.first() {
            Some(b'(' | b'<') => true,
            Some(b'0'..=b'9') => value.len() < rest.len(),
            _ => false,
        }
    })
}

fn has_active_content(bytes: &[u8]) -> bool {
    // `/J#61vaScript` is the same name as `/JavaScript`.
    let bytes = &decode_name_escapes(bytes);
    PDF_ACTIVE_TOKENS.iter().any(|token| contains(bytes, token)) || contains_pdf_script(bytes)
}

fn decode_name_escapes(bytes: &[u8]) -> Vec<u8> {
    let hex = |byte: &u8| (*byte as char).to_digit(16);
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'#'
            && let [high, low, after @ ..] = tail
            && let (Some(high), Some(low)) = (hex(high), hex(low))
        {
            out.push((high * 16 + low) as u8);
            rest = after;
        } else {
            out.push(first);
            rest = tail;
        }
    }
    out
}

/// PDF 1.5+ may pack its objects into compressed "object streams"; return their text.
///
/// shortcut: encrypted PDFs cannot be read here, ClamAV is the only check on them;
/// refuse them if that ever stops being enough.
fn object_streams(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> {
    // Shared by all streams, so a decompression bomb costs at most this much.
    let mut budget: u64 = 64 * 1024 * 1024;
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let object = rest.windows(7).position(|w| w == b"/ObjStm")?;
        rest = &rest[object + 7..];
        let start = rest.windows(6).position(|w| w == b"stream")?;
        let data = rest[start + 6..].trim_ascii_start();
        let mut text = Vec::new();
        // A damaged end still leaves everything before it in `text`.
        let _ = ZlibDecoder::new(data).take(budget).read_to_end(&mut text);
        budget -= text.len() as u64;
        Some(text)
    })
}

/// Structural validation used by the local scanner and as a first gate before
/// handing content to an external engine. It is not a general-purpose AV.
pub fn validate_structure(content_type: &str, bytes: &[u8]) -> Result<(), &'static str> {
    match content_type {
        PDF_CONTENT_TYPE => {
            if bytes.len() < 64 || !bytes.starts_with(b"%PDF-1.") && !bytes.starts_with(b"%PDF-2.")
            {
                return Err("pdf_header_invalid");
            }
            // The EOF marker must be near the end of the file (small trailing allowance).
            let tail_start = bytes.len().saturating_sub(1024);
            if !contains(&bytes[tail_start..], b"%%EOF") {
                return Err("pdf_trailer_missing");
            }
            // Active content is rejected rather than rendered. KeepSafe never
            // previews PDFs inline, and ClamAV remains the production gate.
            // `/OpenAction` is fine: ordinary generators use it to set the zoom,
            // and the dangerous actions it could start are listed by name.
            if has_active_content(bytes) || object_streams(bytes).any(|s| has_active_content(&s)) {
                return Err("pdf_active_content");
            }
            Ok(())
        }
        JPEG_CONTENT_TYPE => {
            if bytes.len() < 32 || !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return Err("jpeg_header_invalid");
            }
            let Some(scan) = bytes.windows(2).position(|pair| pair == [0xFF, 0xDA]) else {
                return Err("jpeg_scan_missing");
            };
            // Phones append their own data (motion photo, depth map) after the image.
            if !contains(&bytes[scan..], &[0xFF, 0xD9]) {
                return Err("jpeg_trailer_missing");
            }
            Ok(())
        }
        PNG_CONTENT_TYPE => {
            const SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            if bytes.len() < 8 + 25 + 12 || !bytes.starts_with(SIGNATURE) {
                return Err("png_header_invalid");
            }
            if &bytes[12..16] != b"IHDR" {
                return Err("png_ihdr_missing");
            }
            let tail_start = bytes.len().saturating_sub(12);
            if &bytes[tail_start + 4..tail_start + 8] != b"IEND" {
                return Err("png_iend_missing");
            }
            Ok(())
        }
        _ => Err("content_type_unsupported"),
    }
}

/// Built-in scanner for local development and tests. Production uses ClamAV
/// (fail-closed) and still applies the structural checks above.
pub fn builtin_scan(content_type: &str, bytes: &[u8]) -> BuiltinVerdict {
    if contains(&bytes[..bytes.len().min(4096)], EICAR_MARKER) {
        return BuiltinVerdict::MalwareDetected("eicar_test_signature");
    }
    match validate_structure(content_type, bytes) {
        Ok(()) => BuiltinVerdict::Clean,
        Err(reason) => BuiltinVerdict::ContentInvalid(reason),
    }
}

/// Produce a safe display/download filename.
///
/// - Strips directory components from both Unix and Windows paths.
/// - Removes control and bidi-override characters.
/// - Keeps letters, digits, spaces, dot, dash, underscore, and parentheses.
/// - Limits length while preserving the extension.
pub fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let mut cleaned: String = base
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .collect();
    cleaned = cleaned
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }
    if cleaned.is_empty() {
        return "dokumen".to_string();
    }
    const MAX_CHARS: usize = 160;
    if cleaned.chars().count() <= MAX_CHARS {
        return cleaned;
    }
    let extension = cleaned
        .rsplit_once('.')
        .filter(|(_, ext)| ext.len() <= 10 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|(_, ext)| format!(".{ext}"))
        .unwrap_or_default();
    let head_len = MAX_CHARS.saturating_sub(extension.chars().count());
    let head: String = cleaned.chars().take(head_len).collect();
    format!("{}{}", head.trim_end_matches([' ', '.']), extension)
}

/// ASCII-only fallback filename for the `Content-Disposition` header.
///
/// Non-ASCII and unsafe characters are dropped (not replaced with visible
/// noise), whitespace is collapsed, and an empty result falls back to a
/// generic name with the verified extension. Modern clients receive the real
/// Unicode name through the RFC 5987 `filename*` parameter.
pub fn ascii_fallback_filename(filename: &str, content_type: &str) -> String {
    let mapped: String = filename
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut cleaned = mapped.split_whitespace().collect::<Vec<_>>().join(" ");
    while cleaned.contains(" .") {
        cleaned = cleaned.replace(" .", ".");
    }
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }
    // Trim separators at the edges, but keep a leading dot for now so that a
    // name like ".pdf" (from an all non-ASCII stem) still exposes its empty stem.
    let cleaned = cleaned
        .trim_matches(|c: char| matches!(c, ' ' | '_' | '-'))
        .trim_end_matches('.');
    let stem = cleaned.rsplit_once('.').map_or(cleaned, |(stem, _)| stem);
    if !stem.chars().any(|c| c.is_ascii_alphanumeric()) {
        format!("dokumen.{}", extension_for(content_type))
    } else {
        cleaned.trim_start_matches('.').to_string()
    }
}

pub fn extension_for(content_type: &str) -> &'static str {
    match content_type {
        PDF_CONTENT_TYPE => "pdf",
        JPEG_CONTENT_TYPE => "jpg",
        PNG_CONTENT_TYPE => "png",
        _ => "bin",
    }
}

pub fn content_type_label(content_type: &str) -> &'static str {
    match content_type {
        PDF_CONTENT_TYPE => "PDF",
        JPEG_CONTENT_TYPE => "JPEG",
        PNG_CONTENT_TYPE => "PNG",
        _ => "Berkas",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_pdf() -> Vec<u8> {
        let mut pdf =
            b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n"
                .to_vec();
        pdf.extend_from_slice(&[b' '; 32]);
        pdf.extend_from_slice(b"%%EOF\n");
        pdf
    }

    #[test]
    fn detects_magic_bytes_and_ignores_extension() {
        assert_eq!(
            detect_content_type(b"%PDF-1.7 rest"),
            Some(PDF_CONTENT_TYPE)
        );
        assert_eq!(
            detect_content_type(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(JPEG_CONTENT_TYPE)
        );
        assert_eq!(
            detect_content_type(b"\x89PNG\r\n\x1a\nrest"),
            Some(PNG_CONTENT_TYPE)
        );
        assert_eq!(detect_content_type(b"<html>not allowed</html>"), None);
        assert_eq!(detect_content_type(b"PK\x03\x04zip"), None);
    }

    #[test]
    fn structural_pdf_checks_reject_active_content_and_missing_trailer() {
        let pdf = minimal_pdf();
        assert!(validate_structure(PDF_CONTENT_TYPE, &pdf).is_ok());

        let mut active = minimal_pdf();
        active.extend_from_slice(b"\n/JavaScript (alert(1))");
        active.extend_from_slice(b"\n%%EOF\n");
        assert_eq!(
            validate_structure(PDF_CONTENT_TYPE, &active),
            Err("pdf_active_content")
        );

        assert_eq!(
            validate_structure(PDF_CONTENT_TYPE, b"%PDF-1.7\nshort"),
            Err("pdf_header_invalid")
        );
    }

    #[test]
    fn ordinary_receipts_are_not_mistaken_for_active_content() {
        let with = |extra: &[u8]| {
            let mut pdf = minimal_pdf();
            pdf.extend_from_slice(extra);
            pdf.extend_from_slice(b"\n%%EOF\n");
            validate_structure(PDF_CONTENT_TYPE, &pdf)
        };
        assert!(with(b"stream \x9c/JS\x81\x02 endstream").is_ok());
        assert!(with(b"/OpenAction [3 0 R /FitH null]").is_ok());
        for script in [&b"/JS(app.alert(1))"[..], b"/JS 12 0 R", b"/JS\n<61>"] {
            assert_eq!(with(script), Err("pdf_active_content"));
        }
    }

    #[test]
    fn active_content_is_found_inside_compressed_objects_and_escaped_names() {
        let packed = |content: &[u8]| {
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::Write::write_all(&mut encoder, content).expect("compress");
            let mut pdf = minimal_pdf();
            pdf.extend_from_slice(b"\n5 0 obj << /Type /ObjStm /Filter /FlateDecode >> stream\r\n");
            pdf.extend_from_slice(&encoder.finish().expect("compress"));
            pdf.extend_from_slice(b"\nendstream\n%%EOF\n");
            validate_structure(PDF_CONTENT_TYPE, &pdf)
        };
        assert!(packed(b"1 0 << /Type /Page >>").is_ok());
        assert_eq!(
            packed(b"1 0 << /S /JavaScript /JS (app.alert(1)) >>"),
            Err("pdf_active_content")
        );
        assert_eq!(packed(b"<< /S /L#61unch >>"), Err("pdf_active_content"));
    }

    #[test]
    fn jpeg_may_carry_phone_data_after_the_image_but_must_be_complete() {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg.extend([0; 32]);
        jpeg.extend([0xFF, 0xDA, 1, 2, 3]);
        assert_eq!(
            validate_structure(JPEG_CONTENT_TYPE, &jpeg),
            Err("jpeg_trailer_missing")
        );
        jpeg.extend([0xFF, 0xD9]);
        assert!(validate_structure(JPEG_CONTENT_TYPE, &jpeg).is_ok());
        jpeg.extend(b"MotionPhoto_Data");
        assert!(validate_structure(JPEG_CONTENT_TYPE, &jpeg).is_ok());
    }

    #[test]
    fn builtin_scanner_detects_eicar_and_clean_pdf() {
        let mut eicar = minimal_pdf();
        let marker = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE";
        eicar.extend_from_slice(marker);
        assert_eq!(
            builtin_scan(PDF_CONTENT_TYPE, &eicar),
            BuiltinVerdict::MalwareDetected("eicar_test_signature")
        );
        assert_eq!(
            builtin_scan(PDF_CONTENT_TYPE, &minimal_pdf()),
            BuiltinVerdict::Clean
        );
    }

    #[test]
    fn filename_sanitization_strips_paths_and_unsafe_characters() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(
            sanitize_filename("C:\\Users\\me\\Nota Laptop (1).pdf"),
            "Nota Laptop (1).pdf"
        );
        assert_eq!(sanitize_filename("nota<script>.pdf"), "nota_script_.pdf");
        assert_eq!(sanitize_filename("   ...   "), "dokumen");
    }

    #[test]
    fn ascii_fallback_filename_is_safe_and_keeps_the_extension() {
        assert_eq!(
            ascii_fallback_filename("Nota Laptop Ñ.pdf", "application/pdf"),
            "Nota Laptop.pdf"
        );
        assert_eq!(
            ascii_fallback_filename("laporan\"akhir\".pdf", "application/pdf"),
            "laporan akhir.pdf"
        );
        assert_eq!(
            ascii_fallback_filename("日本語.pdf", "application/pdf"),
            "dokumen.pdf"
        );
        assert_eq!(
            ascii_fallback_filename("...nota...akhir.pdf", "application/pdf"),
            "nota.akhir.pdf"
        );
        assert_eq!(
            ascii_fallback_filename("日本語", "image/png"),
            "dokumen.png"
        );
        assert_eq!(ascii_fallback_filename("", "image/jpeg"), "dokumen.jpg");
    }

    #[test]
    fn filename_truncation_preserves_extension() {
        let raw = format!("{}.pdf", "a".repeat(300));
        let clean = sanitize_filename(&raw);
        assert!(clean.ends_with(".pdf"));
        assert_eq!(clean.chars().count(), 160);
    }

    #[test]
    fn state_machine_allows_scan_failure_and_deletion_interrupt() {
        use FileStatus::*;
        assert!(can_transition(PendingUpload, Scanning));
        assert!(can_transition(Scanning, Available));
        assert!(can_transition(Scanning, Rejected));
        assert!(can_transition(Scanning, Failed));
        assert!(can_transition(Scanning, Deleting));
        assert!(can_transition(Available, Failed));
        assert!(can_transition(Deleting, Deleted));
        assert!(!can_transition(Rejected, Available));
        assert!(!can_transition(Deleted, Available));
        assert!(!can_transition(PendingUpload, Available));
        assert!(!can_transition(Available, Scanning));
    }
}
