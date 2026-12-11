//! 1:1 port of `packages/gui-extensions/src/browser/profile.ts`.

use crate::gui_extensions::sdk::core::Persisted;
use crate::util::uuid::uuid;
use anyhow::Result;
use serde_json::{Value, json};
use std::fmt::Write as _;
use url::Url;

/// Subset of `ServerEndpoint` fields used to derive a browser storage profile key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileServer {
    pub id: String,
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
    0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
    0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
    0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
    0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
    0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
    0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
    0xc671_78f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;

        for (&k, &word) in SHA256_K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

fn is_uuid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

/// Account and conversation on this desktop. The managed server's loopback port may change across boots.
pub fn profile_key(server: &ProfileServer, session_id: &str) -> Result<String> {
    let identity: Value = if server.id == "sidecar" {
        json!([server.id])
    } else {
        let origin = Url::parse(&server.url)?.origin().ascii_serialization();
        let account: Value = match &server.username {
            Some(username) => Value::String(username.clone()),
            None => match server.password.as_deref() {
                Some(password) if !password.is_empty() => Value::String("opencode".to_string()),
                _ => Value::Null,
            },
        };
        json!([server.id, origin, account])
    };
    let serialized = serde_json::to_string(&json!([identity, session_id]))?;
    Ok(sha256_hex(serialized.as_bytes()))
}

/// Synchronous main-process key/value storage surface required by [`browser_profile`].
pub trait ProfileStorage {
    type Handle: Persisted<Option<String>>;

    fn store(&self, key: &str, initial: Option<String>) -> Self::Handle;
    fn remove(&self, key: &str);
}

/// Persistent Electron/Chromium browser partition handle for a single conversation profile.
pub struct BrowserProfile<S: ProfileStorage> {
    storage: S,
    store_key: String,
    stored: S::Handle,
}

impl<S: ProfileStorage> BrowserProfile<S> {
    pub fn partition(&self) -> Option<String> {
        let id = self.stored.value().flatten()?;
        if !is_uuid(&id) {
            return None;
        }
        Some(format!("persist:redcode-browser-{id}"))
    }

    pub fn enable(&self) {
        self.stored.set(Some(uuid()));
    }

    pub fn remove(&self) {
        self.storage.remove(&self.store_key);
    }
}

pub fn browser_profile<S: ProfileStorage>(storage: S, key: &str) -> BrowserProfile<S> {
    let store_key = format!("profile:{key}");
    let stored = storage.store(&store_key, None);
    BrowserProfile {
        storage,
        store_key,
        stored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct MemoryStorage {
        entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
    }

    struct MemoryHandle {
        entries: Arc<Mutex<BTreeMap<String, Option<String>>>>,
        key: String,
        initial: Option<String>,
    }

    impl Persisted<Option<String>> for MemoryHandle {
        fn value(&self) -> Option<Option<String>> {
            let guard = self.entries.lock().unwrap();
            Some(guard.get(&self.key).cloned().unwrap_or_else(|| self.initial.clone()))
        }

        fn ready(&self) -> bool {
            true
        }

        fn update(&self, mutate: Box<dyn FnOnce(&mut Option<String>)>) {
            let mut val = self.value().flatten();
            mutate(&mut val);
            self.set(val);
        }

        fn set(&self, next: Option<String>) {
            self.entries.lock().unwrap().insert(self.key.clone(), next);
        }
    }

    impl ProfileStorage for MemoryStorage {
        type Handle = MemoryHandle;

        fn store(&self, key: &str, initial: Option<String>) -> Self::Handle {
            MemoryHandle {
                entries: Arc::clone(&self.entries),
                key: key.to_string(),
                initial,
            }
        }

        fn remove(&self, key: &str) {
            self.entries.lock().unwrap().remove(key);
        }
    }

    #[test]
    fn browser_storage_follows_the_local_conversation_across_ports_and_never_crosses_remote_accounts_or_conversations()
     {
        let server = ProfileServer {
            id: "sidecar".to_string(),
            url: "http://127.0.0.1:4096".to_string(),
            username: None,
            password: None,
        };
        let session = "ses_profile";
        let local = profile_key(&server, session).unwrap();
        assert_eq!(
            profile_key(
                &ProfileServer {
                    url: "http://127.0.0.1:5173".to_string(),
                    ..server.clone()
                },
                session
            )
            .unwrap(),
            local
        );
        assert_ne!(profile_key(&server, "ses_other").unwrap(), local);

        let remote = ProfileServer {
            id: "remote-a".to_string(),
            url: "https://workspace.example.test".to_string(),
            username: Some("alice".to_string()),
            password: Some("example".to_string()),
        };
        let key = profile_key(&remote, session).unwrap();
        assert_ne!(key, local);
        assert_eq!(
            profile_key(
                &ProfileServer {
                    password: Some("rotated".to_string()),
                    ..remote.clone()
                },
                session
            )
            .unwrap(),
            key
        );
        assert_ne!(
            profile_key(
                &ProfileServer {
                    username: Some("bob".to_string()),
                    ..remote.clone()
                },
                session
            )
            .unwrap(),
            key
        );
        assert_ne!(
            profile_key(
                &ProfileServer {
                    id: "remote-b".to_string(),
                    ..remote.clone()
                },
                session
            )
            .unwrap(),
            key
        );
        assert_ne!(
            profile_key(
                &ProfileServer {
                    url: "https://workspace.example.test:8443".to_string(),
                    ..remote.clone()
                },
                session
            )
            .unwrap(),
            key
        );
        assert_ne!(
            profile_key(
                &ProfileServer {
                    id: remote.id.clone(),
                    url: remote.url.clone(),
                    username: None,
                    password: None,
                },
                session
            )
            .unwrap(),
            key
        );
    }

    #[test]
    fn sha256_matches_fips_180_4_vectors_and_browser_profile_persists_partition() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let storage = MemoryStorage::default();
        let profile = browser_profile(storage, "abc");
        assert_eq!(profile.partition(), None);
        profile.enable();
        let part = profile.partition().expect("partition should be set");
        assert!(part.starts_with("persist:redcode-browser-"));
        profile.remove();
        assert_eq!(profile.partition(), None);
    }
}
