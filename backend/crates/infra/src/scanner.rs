//! Malware scanning adapters.
//!
//! `BuiltinScanner` is a local-only, fail-closed structural + EICAR scanner.
//! `ClamAvScanner` runs the built-in checks first, then streams the bytes to a
//! ClamAV daemon over the INSTREAM protocol. Any scanner/network failure is
//! returned as an error so the job retries and the file never becomes available.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use keepsafe_application::ports::{MalwareScanner, ScanError, ScanOutcome};
use keepsafe_domain::file::{BuiltinVerdict, builtin_scan};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::settings::ScannerSettings;

pub struct BuiltinScanner;

#[async_trait]
impl MalwareScanner for BuiltinScanner {
    async fn scan(&self, content_type: &str, bytes: &[u8]) -> Result<ScanOutcome, ScanError> {
        Ok(match builtin_scan(content_type, bytes) {
            BuiltinVerdict::Clean => ScanOutcome::Clean,
            BuiltinVerdict::MalwareDetected(reason) => {
                let _ = reason;
                ScanOutcome::MalwareDetected
            }
            BuiltinVerdict::ContentInvalid(reason) => {
                ScanOutcome::ContentInvalid(reason.to_string())
            }
        })
    }

    fn engine_name(&self) -> &'static str {
        "builtin-structural-eicar"
    }
}

pub struct ClamAvScanner {
    addr: String,
    timeout: Duration,
}

impl ClamAvScanner {
    pub fn new(addr: String) -> Self {
        Self {
            addr,
            timeout: Duration::from_secs(45),
        }
    }

    async fn stream_to_clamd(&self, bytes: &[u8]) -> Result<String, ScanError> {
        let fut = async {
            let mut stream = TcpStream::connect(&self.addr)
                .await
                .map_err(|_| ScanError::Unavailable("connection failed".to_string()))?;
            stream
                .write_all(b"zINSTREAM\0")
                .await
                .map_err(|_| ScanError::Unavailable("write command failed".to_string()))?;
            for chunk in bytes.chunks(64 * 1024) {
                let len = (chunk.len() as u32).to_be_bytes();
                stream
                    .write_all(&len)
                    .await
                    .map_err(|_| ScanError::Unavailable("write chunk header failed".to_string()))?;
                stream
                    .write_all(chunk)
                    .await
                    .map_err(|_| ScanError::Unavailable("write chunk failed".to_string()))?;
            }
            stream
                .write_all(&0u32.to_be_bytes())
                .await
                .map_err(|_| ScanError::Unavailable("write terminator failed".to_string()))?;
            stream
                .flush()
                .await
                .map_err(|_| ScanError::Unavailable("flush failed".to_string()))?;

            let mut response = Vec::with_capacity(256);
            let mut buffer = [0u8; 512];
            loop {
                let read = stream
                    .read(&mut buffer)
                    .await
                    .map_err(|_| ScanError::Unavailable("read failed".to_string()))?;
                if read == 0 {
                    break;
                }
                response.extend_from_slice(&buffer[..read]);
                if response.contains(&0) || response.len() > 4096 {
                    break;
                }
            }
            Ok::<String, ScanError>(
                String::from_utf8_lossy(&response)
                    .trim_matches('\0')
                    .trim()
                    .to_string(),
            )
        };
        tokio::time::timeout(self.timeout, fut)
            .await
            .map_err(|_| ScanError::Unavailable("scanner timeout".to_string()))?
    }
}

#[async_trait]
impl MalwareScanner for ClamAvScanner {
    async fn scan(&self, content_type: &str, bytes: &[u8]) -> Result<ScanOutcome, ScanError> {
        // Always apply the allowlist structural/active-content gate first.
        match builtin_scan(content_type, bytes) {
            BuiltinVerdict::MalwareDetected(_) => return Ok(ScanOutcome::MalwareDetected),
            BuiltinVerdict::ContentInvalid(reason) => {
                return Ok(ScanOutcome::ContentInvalid(reason.to_string()));
            }
            BuiltinVerdict::Clean => {}
        }

        let response = self.stream_to_clamd(bytes).await?;
        let lower = response.to_ascii_lowercase();
        if lower.ends_with("ok") || lower.ends_with("ok\0") {
            Ok(ScanOutcome::Clean)
        } else if lower.contains("found") {
            Ok(ScanOutcome::MalwareDetected)
        } else {
            // Anything other than an explicit OK/FOUND is treated as failure,
            // never as clean.
            Err(ScanError::Unavailable(
                "unexpected scanner response".to_string(),
            ))
        }
    }

    fn engine_name(&self) -> &'static str {
        "clamav-instream"
    }
}

pub fn build_scanner(settings: &ScannerSettings) -> Arc<dyn MalwareScanner> {
    match settings {
        ScannerSettings::Builtin => Arc::new(BuiltinScanner),
        ScannerSettings::ClamAv { addr } => Arc::new(ClamAvScanner::new(addr.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keepsafe_domain::file::{PDF_CONTENT_TYPE, detect_content_type};

    fn minimal_pdf() -> Vec<u8> {
        let mut pdf =
            b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n"
                .to_vec();
        pdf.extend_from_slice(&[b' '; 64]);
        pdf.extend_from_slice(b"%%EOF\n");
        pdf
    }

    #[tokio::test]
    async fn builtin_scanner_classifies_clean_eicar_and_invalid() {
        let scanner = BuiltinScanner;
        let pdf = minimal_pdf();
        assert_eq!(detect_content_type(&pdf), Some(PDF_CONTENT_TYPE));
        assert_eq!(
            scanner.scan(PDF_CONTENT_TYPE, &pdf).await.expect("scan"),
            ScanOutcome::Clean
        );

        let mut eicar = pdf.clone();
        eicar.extend_from_slice(b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE");
        assert_eq!(
            scanner.scan(PDF_CONTENT_TYPE, &eicar).await.expect("scan"),
            ScanOutcome::MalwareDetected
        );

        assert!(matches!(
            scanner
                .scan(PDF_CONTENT_TYPE, b"%PDF-1.7\nnot complete")
                .await
                .expect("scan"),
            ScanOutcome::ContentInvalid(_)
        ));
    }

    #[tokio::test]
    async fn clamav_unreachable_is_an_error_not_clean() {
        let scanner = ClamAvScanner::new("127.0.0.1:1".to_string());
        let result = scanner.scan(PDF_CONTENT_TYPE, &minimal_pdf()).await;
        assert!(matches!(result, Err(ScanError::Unavailable(_))));
    }
}
