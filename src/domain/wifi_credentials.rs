//! Bounded persistent Wi-Fi record. Two flash copies use generations and
//! SHA-256 to reject incomplete writes; this is integrity, not encryption.
use crate::wifi_fsm::valid_credentials;
use heapless::String;
use sha2::{Digest, Sha256};

pub const RECORD_SIZE: usize = 256;
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub ssid: String<32>,
    pub password: String<63>,
}
impl Credentials {
    pub fn new(ssid: &str, password: &str) -> Option<Self> {
        if !valid_credentials(ssid, password) {
            return None;
        }
        let mut result = Self {
            ssid: String::new(),
            password: String::new(),
        };
        result.ssid.push_str(ssid).ok()?;
        result.password.push_str(password).ok()?;
        Some(result)
    }
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Record {
    pub generation: u32,
    pub confirmed: Option<Credentials>,
    pub pending: Option<Credentials>,
    pub setup: bool,
    /// None uses build defaults. DCW1 byte 9 was previously zero.
    pub sensors: Option<u8>,
}

fn put(out: &mut [u8], value: &Option<Credentials>) {
    if let Some(c) = value {
        out[0] = c.ssid.len() as u8;
        out[1] = c.password.len() as u8;
        out[2..2 + c.ssid.len()].copy_from_slice(c.ssid.as_bytes());
        out[34..34 + c.password.len()].copy_from_slice(c.password.as_bytes());
    }
}
fn get(bytes: &[u8]) -> Option<Option<Credentials>> {
    let ssid_len = usize::from(bytes[0]);
    let pass_len = usize::from(bytes[1]);
    if ssid_len == 0 && pass_len == 0 {
        return Some(None);
    }
    if ssid_len > 32 || pass_len > 63 {
        return None;
    }
    Some(Some(Credentials::new(
        core::str::from_utf8(&bytes[2..2 + ssid_len]).ok()?,
        core::str::from_utf8(&bytes[34..34 + pass_len]).ok()?,
    )?))
}
impl Record {
    pub fn encode(&self) -> [u8; RECORD_SIZE] {
        let mut out = [0; RECORD_SIZE];
        out[..4].copy_from_slice(b"DCW1");
        out[4..8].copy_from_slice(&self.generation.to_le_bytes());
        out[8] = u8::from(self.setup);
        out[9] = self.sensors.map_or(0, |bits| 0x80 | bits);
        put(&mut out[12..109], &self.confirmed);
        put(&mut out[109..206], &self.pending);
        let hash = Sha256::digest(&out[..224]);
        out[224..].copy_from_slice(&hash);
        out
    }
    pub fn decode(bytes: &[u8; RECORD_SIZE]) -> Option<Self> {
        if &bytes[..4] != b"DCW1"
            || bytes[8] > 1
            || Sha256::digest(&bytes[..224])[..] != bytes[224..]
        {
            return None;
        }
        Some(Self {
            generation: u32::from_le_bytes(bytes[4..8].try_into().ok()?),
            sensors: match bytes[9] {
                0 => None,
                b @ 0x80..=0x8f => Some(b & 15),
                _ => return None,
            },
            setup: bytes[8] == 1,
            confirmed: get(&bytes[12..109])?,
            pending: get(&bytes[109..206])?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensor_settings_roundtrip() {
        for sensors in (0..16).map(Some).chain(core::iter::once(None)) {
            let r = Record {
                sensors,
                ..Record::default()
            };
            assert!(Record::decode(&r.encode()) == Some(r));
        }
    }
    #[test]
    fn record_roundtrip_and_torn_write() {
        let record = Record {
            generation: 42,
            confirmed: Credentials::new("old", "old-pass"),
            pending: Credentials::new("new", "new-pass"),
            setup: false,
            sensors: Some(9),
        };
        let mut bytes = record.encode();
        assert!(Record::decode(&bytes) == Some(record));
        bytes[100] ^= 1;
        assert!(Record::decode(&bytes).is_none());
        assert!(Record::decode(&[0xff; RECORD_SIZE]).is_none());
    }
}
