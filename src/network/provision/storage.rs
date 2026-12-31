//! Storage partition reservation: first two sectors for credential copies,
//! third sector for an append-only short-boot counter. Never touches app slots.
use dcleaning::wifi_credentials::{Record, RECORD_SIZE};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use esp_bootloader_esp_idf::partitions::{read_partition_table, PARTITION_TABLE_MAX_LEN};
use esp_storage::FlashStorage;

const BASE: u32 = 0xc10000;
const SECTOR: u32 = 4096;
const RESET: u32 = BASE + 2 * SECTOR;

fn valid_layout(flash: &mut FlashStorage<'_>) -> bool {
    if ReadNorFlash::capacity(flash) < 0x1000000 {
        return false;
    }
    let mut buf = [0; PARTITION_TABLE_MAX_LEN];
    let Ok(table) = read_partition_table(flash, &mut buf) else {
        return false;
    };
    let mut found = false;
    for p in table.iter() {
        let Some(end) = p.offset().checked_add(p.len()) else {
            return false;
        };
        if p.offset() < RESET + SECTOR && end > BASE {
            if found
                || p.offset() != BASE
                || p.raw_type() != 1
                || p.raw_subtype() != 0x82
                || p.len() < 3 * SECTOR
                || p.flags() != 0
            {
                return false;
            }
            found = true;
        }
    }
    found
}

fn latest(flash: &mut FlashStorage<'_>) -> Result<Option<(u32, Record)>, ()> {
    let mut result: Option<(u32, Record)> = None;
    let mut unknown = false;
    for addr in [BASE, BASE + SECTOR] {
        let mut bytes = [0; RECORD_SIZE];
        flash.read(addr, &mut bytes).map_err(|_| ())?;
        if let Some(record) = Record::decode(&bytes) {
            if result
                .as_ref()
                .is_none_or(|(_, old)| record.generation > old.generation)
            {
                result = Some((addr, record));
            }
        } else if bytes != [0xff; RECORD_SIZE] {
            unknown = true;
        }
    }
    if result.is_none() && unknown {
        Err(())
    } else {
        Ok(result)
    }
}
pub fn sensor_profile(flash: &mut FlashStorage<'_>) -> Option<u8> {
    if !valid_layout(flash) {
        return None;
    }
    latest(flash).ok().flatten()?.1.sensors
}

pub fn save(flash: &mut FlashStorage<'_>, mut record: Record) -> Result<(), ()> {
    if !valid_layout(flash) {
        return Err(());
    }
    let old = latest(flash)?;
    let addr = old
        .as_ref()
        .map_or(BASE, |(a, _)| if *a == BASE { BASE + SECTOR } else { BASE });
    record.generation = old
        .as_ref()
        .map_or(Some(1), |(_, r)| r.generation.checked_add(1))
        .ok_or(())?;
    let bytes = record.encode();
    flash.erase(addr, addr + SECTOR).map_err(|_| ())?;
    NorFlash::write(flash, addr, &bytes).map_err(|_| ())?;
    let mut check = [0; RECORD_SIZE];
    flash.read(addr, &mut check).map_err(|_| ())?;
    if check == bytes {
        Ok(())
    } else {
        Err(())
    }
}

// Records (magic, counter, complement, end magic) each occupy a fresh word.
// A completed stable boot appends zero, without erasing on every boot.
fn counter(flash: &mut FlashStorage<'_>, next: Option<u8>) -> Result<u8, ()> {
    let mut count = 0;
    let mut free = None;
    let mut recognized = false;
    let mut unknown = false;
    for i in 0..SECTOR / 4 {
        let mut word = [0; 4];
        let addr = RESET + i * 4;
        flash.read(addr, &mut word).map_err(|_| ())?;
        if word == [0xff; 4] {
            free = Some(addr);
            break;
        }
        if word[0] == 0xa5 && word[2] == !word[1] && word[3] == 0x5a && word[1] <= 3 {
            count = word[1];
            recognized = true;
        } else {
            unknown = true;
        }
    }
    if unknown && !recognized {
        return Err(());
    }
    let value = next.unwrap_or(count.saturating_add(1).min(3));
    let address = match free {
        Some(addr) => addr,
        None => {
            flash.erase(RESET, RESET + SECTOR).map_err(|_| ())?;
            RESET
        }
    };
    let word = [0xa5, value, !value, 0x5a];
    NorFlash::write(flash, address, &word).map_err(|_| ())?;
    let mut check = [0; 4];
    flash.read(address, &mut check).map_err(|_| ())?;
    if check != word {
        return Err(());
    }
    Ok(value)
}

pub fn boot(flash: &mut FlashStorage<'_>) -> Result<(Record, bool), ()> {
    if !valid_layout(flash) {
        return Err(());
    }
    let record = latest(flash)?.map_or_else(Record::default, |(_, r)| r);
    // EN/reset and power cycling can both appear as ChipPowerOn. Never count
    // deliberate software reboots (OTA, credential trial).
    let physical = matches!(
        esp_hal::system::reset_reason(),
        Some(esp_hal::rtc_cntl::SocResetReason::ChipPowerOn)
    );
    let count = counter(flash, if physical { None } else { Some(0) })?;
    Ok((record, count >= 3))
}
pub fn clear_gesture(flash: &mut FlashStorage<'_>) {
    if valid_layout(flash) && latest(flash).is_ok() && counter(flash, Some(0)).is_err() {
        esp_println::println!("Wi-Fi setup reset counter clear failed");
    }
}
