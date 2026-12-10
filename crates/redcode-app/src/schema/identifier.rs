//! 1:1 port of `packages/schema/src/identifier.ts`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const LENGTH: usize = 26;
const CHARS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

static STATE: Mutex<(u64, u64)> = Mutex::new((0, 0));
static ENTROPY_SEQ: AtomicU64 = AtomicU64::new(1);

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn random_bytes(count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let seq = ENTROPY_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let state = RandomState::new();
        let mut hasher = state.build_hasher();
        hasher.write_u64(seq);
        hasher.write_u64(nanos);
        let chunk = hasher.finish().to_le_bytes();
        let remaining = count - out.len();
        out.extend_from_slice(&chunk[..remaining.min(chunk.len())]);
    }
    out
}

pub fn ascending() -> String {
    create(false, None)
}

pub fn descending() -> String {
    create(true, None)
}

pub fn create(descending: bool, timestamp: Option<u64>) -> String {
    let ts = timestamp.unwrap_or_else(now_millis);
    let counter = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if ts != guard.0 {
            guard.0 = ts;
            guard.1 = 0;
        }
        guard.1 += 1;
        guard.1
    };

    let current: u64 = (ts << 12).wrapping_add(counter);
    let value: u64 = if descending { !current } else { current };

    let mut id = String::with_capacity(LENGTH);
    for index in 0..6 {
        let byte = ((value >> (40 - 8 * index)) & 0xff) as u8;
        id.push_str(&format!("{byte:02x}"));
    }
    for byte in random_bytes(LENGTH - 12) {
        id.push(CHARS[(byte % 62) as usize] as char);
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_monotonic_26_char_ascending_and_descending_identifiers() {
        let a1 = create(false, Some(1_700_000_000_000));
        let a2 = create(false, Some(1_700_000_000_000));
        assert_eq!(a1.len(), 26);
        assert_eq!(a2.len(), 26);
        assert!(a1[..12] < a2[..12]);

        let d1 = create(true, Some(1_700_000_000_001));
        let d2 = create(true, Some(1_700_000_000_001));
        assert_eq!(d1.len(), 26);
        assert_eq!(d2.len(), 26);
        assert!(d1[..12] > d2[..12]);

        assert_eq!(ascending().len(), 26);
        assert_eq!(descending().len(), 26);
    }
}
