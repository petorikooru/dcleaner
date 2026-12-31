//! Exclusive flash owner: validate the partition table and atomically select
//! an inactive application with the ESP-IDF two-sector OTA metadata format.
use embassy_time::Timer;
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use esp_bootloader_esp_idf::partitions::{read_partition_table, PARTITION_TABLE_MAX_LEN};
use esp_storage::FlashStorage;
use sha2::{Digest, Sha256};

const SECTOR: u32 = 4096;
const SLOT_SIZE: u32 = 0x600000;
const DATA: u32 = 0xd000;
const SLOTS: [u32; 2] = [0x10000, 0x610000];

#[derive(Debug)]
pub enum Error {
    Layout,
    Capacity,
    PartitionTable,
    RunningPartition,
    Flash,
    Metadata,
    Digest,
}

impl Error {
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Layout => "OTA_PARTITION_LAYOUT_INVALID",
            Self::Capacity => "OTA_FLASH_CAPACITY_TOO_SMALL",
            Self::PartitionTable => "OTA_PARTITION_TABLE_INVALID",
            Self::RunningPartition => "OTA_RUNNING_PARTITION_UNKNOWN",
            Self::Flash => "OTA_FLASH_IO_FAILED",
            Self::Metadata => "OTA_BOOT_METADATA_INVALID",
            Self::Digest => "OTA_DIGEST_MISMATCH",
        }
    }
}

#[derive(Clone, Copy)]
struct Entry {
    seq: u32,
    state: u32,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

impl Entry {
    fn parse(bytes: &[u8; 32]) -> Option<Self> {
        let seq = word(bytes, 0);
        let state = word(bytes, 24);
        if seq == 0
            || seq == u32::MAX
            || dcleaning::ota_protocol::metadata_crc(seq) != word(bytes, 28)
            || !matches!(state, 0..=4 | u32::MAX)
        {
            return None;
        }
        Some(Self { seq, state })
    }
    fn slot(self) -> usize {
        ((self.seq - 1) % 2) as usize
    }
    fn bootable(self) -> bool {
        matches!(self.state, 0..=2 | u32::MAX)
    }
}

pub struct Target {
    pub running: usize,
    pub unconfirmed: bool,
}

fn entries(flash: &mut FlashStorage<'_>) -> Result<[Option<Entry>; 2], Error> {
    let mut result = [None; 2];
    for (index, entry) in result.iter_mut().enumerate() {
        let mut bytes = [0; 32];
        flash
            .read(DATA + index as u32 * SECTOR, &mut bytes)
            .map_err(|_| Error::Flash)?;
        *entry = Entry::parse(&bytes);
        // Unknown/corrupt metadata is never interpreted as an existing slot.
    }
    Ok(result)
}

fn active(entries: &[Option<Entry>; 2]) -> Option<(usize, Entry)> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.filter(|e| e.bootable()).map(|e| (i, e)))
        .max_by_key(|(_, e)| e.seq)
}

fn write_entry(flash: &mut FlashStorage<'_>, sector: usize, entry: Entry) -> Result<(), Error> {
    let address = DATA + sector as u32 * SECTOR;
    let mut bytes = [0xff; 32];
    bytes[0..4].copy_from_slice(&entry.seq.to_le_bytes());
    bytes[24..28].copy_from_slice(&entry.state.to_le_bytes());
    bytes[28..32].copy_from_slice(&dcleaning::ota_protocol::metadata_crc(entry.seq).to_le_bytes());
    flash
        .erase(address, address + SECTOR)
        .map_err(|_| Error::Flash)?;
    NorFlash::write(flash, address, &bytes).map_err(|_| Error::Flash)?;
    let mut check = [0; 32];
    flash.read(address, &mut check).map_err(|_| Error::Flash)?;
    if bytes != check {
        return Err(Error::Metadata);
    }
    Ok(())
}

pub fn inspect(flash: &mut FlashStorage<'_>) -> Result<Target, Error> {
    let mut buffer = [0; PARTITION_TABLE_MAX_LEN];
    let capacity = ReadNorFlash::capacity(flash);
    esp_println::println!("OTA flash capacity: {} bytes", capacity);
    if capacity < 0x1000000 {
        return Err(Error::Capacity);
    }
    let table = read_partition_table(flash, &mut buffer).map_err(|_| Error::PartitionTable)?;
    let running = table
        .booted_partition()
        .map_err(|_| Error::RunningPartition)?
        .ok_or(Error::RunningPartition)?;
    esp_println::println!("OTA running partition offset: {:#x}", running.offset());
    let running = SLOTS
        .iter()
        .position(|offset| *offset == running.offset())
        .ok_or(Error::RunningPartition)?;
    let mut found = [false; 3];
    for p in table.iter() {
        esp_println::println!(
            "OTA partition: type={:#x} subtype={:#x} offset={:#x} size={:#x} flags={:#x}",
            p.raw_type(),
            p.raw_subtype(),
            p.offset(),
            p.len(),
            p.flags()
        );
        let expected = match (p.raw_type(), p.raw_subtype()) {
            (0, 0x10) => Some((0, SLOTS[0], SLOT_SIZE)),
            (0, 0x11) => Some((1, SLOTS[1], SLOT_SIZE)),
            (1, 0) => Some((2, DATA, 2 * SECTOR)),
            (0, _) => return Err(Error::Layout),
            _ => None,
        };
        if let Some((i, offset, size)) = expected {
            if found[i] || p.offset() != offset || p.len() != size || p.flags() != 0 {
                return Err(Error::Layout);
            }
            found[i] = true;
        } else {
            let end = p.offset().checked_add(p.len()).ok_or(Error::Layout)?;
            if [
                (DATA, DATA + 2 * SECTOR),
                (SLOTS[0], SLOTS[0] + SLOT_SIZE),
                (SLOTS[1], SLOTS[1] + SLOT_SIZE),
            ]
            .iter()
            .any(|(a, b)| p.offset() < *b && end > *a)
            {
                return Err(Error::Layout);
            }
        }
    }
    if !found.iter().all(|x| *x) {
        return Err(Error::Layout);
    }
    let records = entries(flash)?;
    if let Some((_, entry)) = active(&records) {
        if entry.slot() != running {
            return Err(Error::Metadata);
        }
    } else if running != 0 || records.iter().any(Option::is_some) {
        return Err(Error::Metadata);
    }
    Ok(Target {
        running,
        unconfirmed: active(&records).is_some_and(|(_, e)| matches!(e.state, 0 | 1)),
    })
}

/// Confirm a new boot only after the supervisor reports healthy components.
pub fn confirm(flash: &mut FlashStorage<'_>, target: &Target) -> Result<(), Error> {
    if let Some((sector, entry)) = active(&entries(flash)?) {
        if entry.slot() != target.running {
            return Err(Error::Metadata);
        }
        if matches!(entry.state, 0 | 1) {
            write_entry(flash, sector, Entry { state: 2, ..entry })?;
        }
    }
    Ok(())
}

/// Explicitly reject a failed first boot; preserve previous slot record.
pub fn reject_boot(flash: &mut FlashStorage<'_>, target: &Target) -> Result<(), Error> {
    let (sector, entry) = active(&entries(flash)?).ok_or(Error::Metadata)?;
    if entry.slot() != target.running || !matches!(entry.state, 0 | 1) {
        return Err(Error::Metadata);
    }
    write_entry(flash, sector, Entry { state: 3, ..entry })
}

pub fn write_chunk(
    flash: &mut FlashStorage<'_>,
    target: &Target,
    offset: u32,
    data: &[u8],
) -> Result<(), Error> {
    let address = SLOTS[1 - target.running]
        .checked_add(offset)
        .ok_or(Error::Layout)?;
    let end = offset.checked_add(data.len() as u32).ok_or(Error::Layout)?;
    if end > SLOT_SIZE
        || offset % 2048 != 0
        || data.is_empty()
        || data.len() > SECTOR as usize
        || (offset % SECTOR) + data.len() as u32 > SECTOR
    {
        return Err(Error::Layout);
    }
    if offset % SECTOR == 0 {
        flash
            .erase(address, address + SECTOR)
            .map_err(|_| Error::Flash)?;
    }
    // Flash writes require 4-byte alignment; only the final chunk is padded.
    let aligned = data.len() & !3;
    if aligned != 0 {
        NorFlash::write(flash, address, &data[..aligned]).map_err(|_| Error::Flash)?;
    }
    if aligned != data.len() {
        let mut tail = [0xff; 4];
        tail[..data.len() - aligned].copy_from_slice(&data[aligned..]);
        NorFlash::write(flash, address + aligned as u32, &tail).map_err(|_| Error::Flash)?;
    }
    Ok(())
}

pub async fn verify(
    flash: &mut FlashStorage<'_>,
    target: &Target,
    size: u32,
    expected: [u8; 32],
) -> Result<(), Error> {
    if size > SLOT_SIZE {
        return Err(Error::Layout);
    }
    let mut hash = Sha256::new();
    let mut data = [0; 2048];
    let mut offset = 0;
    while offset < size {
        let count = (size - offset).min(2048) as usize;
        let rounded = (count + 3) & !3;
        flash
            .read(SLOTS[1 - target.running] + offset, &mut data[..rounded])
            .map_err(|_| Error::Flash)?;
        hash.update(&data[..count]);
        offset += count as u32;
        Timer::after_millis(1).await;
    }
    if <[u8; 32]>::from(hash.finalize()) != expected {
        return Err(Error::Digest);
    }
    Ok(())
}

pub fn activate(flash: &mut FlashStorage<'_>, target: &Target) -> Result<(), Error> {
    let mut records = entries(flash)?;
    // Establish the initial OTA0 fallback record before selecting OTA1.
    if active(&records).is_none() && target.running == 0 && records.iter().all(Option::is_none) {
        write_entry(flash, 0, Entry { seq: 1, state: 2 })?;
        records = entries(flash)?;
    }
    let (sector, current) = active(&records).ok_or(Error::Metadata)?;
    if current.slot() != target.running || !matches!(current.state, 2 | u32::MAX) {
        return Err(Error::Metadata);
    }
    let max = records
        .iter()
        .flatten()
        .map(|e| e.seq)
        .max()
        .ok_or(Error::Metadata)?;
    let mut seq = max.checked_add(1).ok_or(Error::Metadata)?;
    if ((seq - 1) % 2) as usize == target.running {
        seq = seq.checked_add(1).ok_or(Error::Metadata)?;
    }
    if seq == u32::MAX {
        return Err(Error::Metadata);
    }
    // Never erase the active selection; a failed write leaves the old image.
    write_entry(flash, 1 - sector, Entry { seq, state: 0 })
}
