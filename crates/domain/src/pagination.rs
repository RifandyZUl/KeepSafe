//! Opaque keyset pagination cursors.
//!
//! A cursor encodes `(created_at in microseconds, id)` using URL-safe base64.
//! Clients must treat it as opaque; tampered cursors are rejected with 422.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use uuid::Uuid;

pub fn encode_cursor(created_at: DateTime<Utc>, id: Uuid) -> String {
    URL_SAFE_NO_PAD.encode(format!("{}:{}", created_at.timestamp_micros(), id))
}

pub fn decode_cursor(cursor: &str) -> Option<(DateTime<Utc>, Uuid)> {
    if cursor.len() > 256 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(cursor).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let (micros, id) = text.split_once(':')?;
    let micros: i64 = micros.parse().ok()?;
    let id = Uuid::parse_str(id).ok()?;
    let created_at = DateTime::from_timestamp_micros(micros)?;
    Some((created_at, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_round_trip() {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let cursor = encode_cursor(now, id);
        let (ts, decoded_id) = decode_cursor(&cursor).expect("valid cursor");
        assert_eq!(ts.timestamp_micros(), now.timestamp_micros());
        assert_eq!(decoded_id, id);
    }

    #[test]
    fn invalid_cursors_are_rejected() {
        assert!(decode_cursor("not-base64!").is_none());
        assert!(decode_cursor("YWJj").is_none());
        assert!(decode_cursor(&"a".repeat(300)).is_none());
    }
}
