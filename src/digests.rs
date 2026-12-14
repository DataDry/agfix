//! Digests and Go buildinfo extraction (pure where possible).

#[cfg(test)]
mod digests_tests;

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

const CHUNK: usize = 8 * 1024 * 1024;

pub fn bytes_sha256(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finalize())
}

/// Chunked file digest — never holds more than CHUNK bytes beyond the reader.
pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Scan for the Go buildinfo marker and extract the first `go1.x[.y]` version.
pub fn go_version(data: &[u8]) -> Option<String> {
    const MARKER: &[u8] = b"Go buildinf";
    let start = find(data, MARKER)? + MARKER.len();
    let window = &data[start..(start + 4096).min(data.len())];
    extract_go_token(window)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn extract_go_token(window: &[u8]) -> Option<String> {
    let mut i = 0;
    while i + 4 <= window.len() {
        if &window[i..i + 4] == b"go1." {
            // collect digits and at most one dot-digit group
            let mut j = i + 4;
            while j < window.len() && window[j].is_ascii_digit() {
                j += 1;
            }
            let mut end = j;
            if j < window.len() && window[j] == b'.' {
                let mut k = j + 1;
                while k < window.len() && window[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 {
                    end = k;
                }
            }
            if end > i + 4 {
                return Some(String::from_utf8_lossy(&window[i..end]).into_owned());
            }
        }
        i += 1;
    }
    None
}
