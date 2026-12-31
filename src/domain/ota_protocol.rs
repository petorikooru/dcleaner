//! Hardware-independent signed OTA wire protocol and state validation.
use core::fmt::Write;
use ed25519_dalek::{Signature, VerifyingKey};
use heapless::String;
use serde::{Deserialize, Serialize};

/// Legacy peers omit transport negotiation and retain stop-and-wait.
pub const LEGACY_CHUNK: usize = 2048;
/// One flash erase sector, keeping the bounded DRAM allocation modest.
pub const CHUNK: usize = 4096;
pub const WINDOW: u32 = 8;
pub const MAX_IMAGE: u32 = 0x600000;
pub const HEADER: usize = 20;
pub const TIMEOUT_SECS: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Challenged,
    Receiving,
    Verifying,
    ReadyToReboot,
}

#[derive(Deserialize)]
pub struct Command<'a> {
    pub command: &'a str,
    #[serde(borrow, alias = "task_id")]
    pub command_id: &'a str,
    pub timestamp: Option<u64>,
    pub nonce: Option<&'a str>,
    pub version: Option<&'a str>,
    pub size: Option<u32>,
    pub sha256: Option<&'a str>,
    pub signature: Option<&'a str>,
    pub chunk_bytes: Option<u32>,
    pub window: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Manifest {
    pub nonce: [u8; 16],
    pub size: u32,
    pub digest: [u8; 32],
    pub version: [u32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Ack {
    pub event: &'static str,
    pub command_id: String<48>,
    pub next_offset: u32,
    pub nonce: Option<String<32>>,
    pub reason: Option<&'static str>,
    pub version: &'static str,
    pub chunk_bytes: Option<u32>,
    pub window: Option<u32>,
}

pub fn hex<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != 2 * N {
        return None;
    }
    let mut result = [0; N];
    for (i, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let digit = |x| match x {
            b'0'..=b'9' => Some(x - b'0'),
            b'a'..=b'f' => Some(x - b'a' + 10),
            _ => None,
        };
        result[i] = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Some(result)
}

pub fn nonce_hex(nonce: &[u8; 16]) -> String<32> {
    let mut out = String::new();
    for byte in nonce {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn version(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let mut result = [0; 3];
    for part in &mut result {
        let s = parts.next()?;
        if s.is_empty()
            || !s.bytes().all(|b| b.is_ascii_digit())
            || (s.len() > 1 && s.starts_with('0'))
        {
            return None;
        }
        *part = s.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(result)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Sign the exact ASCII fields below with Ed25519. A fresh device nonce binds
/// an authorization to a single online session; the signer supplies UTC.
pub fn verify(
    cmd: &Command<'_>,
    base: &str,
    nonce: [u8; 16],
    key: &[u8; 32],
    current: [u32; 3],
) -> Option<Manifest> {
    if cmd.command != "OTA_UPDATE" || !valid_id(cmd.command_id) {
        return None;
    }
    let nonce_text = cmd.nonce?;
    let version_text = cmd.version?;
    let version = version(version_text)?;
    let size = cmd.size?;
    let digest_text = cmd.sha256?;
    let timestamp = cmd.timestamp?;
    if hex::<16>(nonce_text)? != nonce
        || version <= current
        || size < 256
        || size > MAX_IMAGE
        || timestamp < 1_700_000_000
    {
        return None;
    }
    let digest = hex::<32>(digest_text)?;
    let signature = Signature::from_bytes(&hex::<64>(cmd.signature?)?);
    let mut signed = String::<512>::new();
    write!(
        signed,
        "dcleaning-ota-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        base, cmd.command_id, nonce_text, timestamp, version_text, size, digest_text
    )
    .ok()?;
    VerifyingKey::from_bytes(key)
        .ok()?
        .verify_strict(signed.as_bytes(), &signature)
        .ok()?;
    Some(Manifest {
        nonce,
        size,
        digest,
        version,
    })
}

/// Transport knobs are not part of the signed image manifest; they cannot
/// authorize a different image. Accept only the two supported bounded modes.
pub fn transport(chunk_bytes: Option<u32>, window: Option<u32>) -> Option<(u32, u32)> {
    match (chunk_bytes, window) {
        (None, None) => Some((LEGACY_CHUNK as u32, 1)),
        (Some(chunk), Some(window)) if chunk == CHUNK as u32 && window == WINDOW => {
            Some((chunk, window))
        }
        _ => None,
    }
}

pub fn ack_due(offset: u32, size: u32, chunk_bytes: u32, window: u32) -> bool {
    offset == size
        || (offset > 0
            && chunk_bytes
                .checked_mul(window)
                .is_some_and(|span| span != 0 && offset % span == 0))
}

pub fn chunk(payload: &[u8]) -> Option<([u8; 16], u32, &[u8])> {
    let nonce = payload.get(..16)?.try_into().ok()?;
    let offset = u32::from_be_bytes(payload.get(16..HEADER)?.try_into().ok()?);
    let data = payload.get(HEADER..)?;
    if data.is_empty() || data.len() > CHUNK {
        return None;
    }
    Some((nonce, offset, data))
}

/// Validate the ESP image header, target ID and application descriptor version.
/// The signature authenticates the complete image; the bootloader checks its
/// native image integrity again on reboot.
pub fn image_header(data: &[u8], expected: [u32; 3]) -> bool {
    if data.len() < 112
        || data[0] != 0xe9
        || data[12..14] != [9, 0]
        || data[32..36] != [0x32, 0x54, 0xcd, 0xab]
    {
        return false;
    }
    // Application descriptor at byte 32: version +16, project name +48.
    let version_bytes = &data[48..80];
    let project_bytes = &data[80..112];
    let version_end = version_bytes.iter().position(|b| *b == 0).unwrap_or(32);
    let project_end = project_bytes.iter().position(|b| *b == 0).unwrap_or(32);
    core::str::from_utf8(&version_bytes[..version_end])
        .ok()
        .and_then(version)
        == Some(expected)
        && &project_bytes[..project_end] == b"dcleaning"
}

pub fn metadata_crc(seq: u32) -> u32 {
    // Equivalent to ESP ROM crc32_le(0xffffffff, seq LE bytes).
    let mut value = 0u32;
    for byte in seq.to_le_bytes() {
        value ^= u32::from(byte);
        for _ in 0..8 {
            value = (value >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(value & 1));
        }
    }
    !value
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn esp_rom_crc_reference() {
        assert_eq!(metadata_crc(1), 0x4743989a);
        assert_eq!(metadata_crc(2), 0x55f63774);
        assert_eq!(metadata_crc(3), 0xed4a5011);
    }
    #[test]
    fn version_is_numeric() {
        assert!(version("0.10.0") > version("0.2.0"));
        assert_eq!(version("01.0.0"), None);
        assert_eq!(version("1.0"), None);
    }
    #[test]
    fn negotiated_transport_and_ack_boundaries() {
        assert_eq!(transport(None, None), Some((2048, 1)));
        assert_eq!(transport(Some(4096), Some(8)), Some((4096, 8)));
        assert_eq!(transport(Some(4096), Some(9)), None);
        assert_eq!(transport(Some(4096), None), None);
        assert!(!ack_due(4096, 40000, 4096, 8));
        assert!(ack_due(32768, 40000, 4096, 8));
        assert!(ack_due(40000, 40000, 4096, 8));
        assert!(ack_due(2048, 9999, 2048, 1));
    }
    #[test]
    fn chunk_bounds() {
        assert!(chunk(&[0; HEADER]).is_none());
        let mut packet = [0; HEADER + 1];
        packet[19] = 4;
        assert_eq!(chunk(&packet).map(|(_, offset, _)| offset), Some(4));
        assert!(chunk(&[0; HEADER + CHUNK + 1]).is_none());
    }
}
