//! One I2C controller, serialized at the transaction level. No task owns
//! another device's driver or holds the bus while sleeping.
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use embassy_time::{with_timeout, Duration};
use embedded_hal::i2c::{ErrorType, Operation};
use embedded_hal_async::i2c::I2c as AsyncI2c;
use esp_hal::{
    i2c::master::{Error, I2c},
    Async,
};

pub type Bus = Mutex<CriticalSectionRawMutex, I2c<'static, Async>>;

#[derive(Clone, Copy)]
pub struct Device(pub &'static Bus);

#[derive(Debug)]
pub enum BusError {
    Hal(Error),
    Timeout,
}

impl embedded_hal::i2c::Error for BusError {
    fn kind(&self) -> embedded_hal::i2c::ErrorKind {
        match self {
            Self::Hal(error) => embedded_hal::i2c::Error::kind(error),
            Self::Timeout => embedded_hal::i2c::ErrorKind::Other,
        }
    }
}
impl ErrorType for Device {
    type Error = BusError;
}

impl AsyncI2c for Device {
    async fn transaction(
        &mut self,
        address: u8,
        ops: &mut [Operation<'_>],
    ) -> Result<(), Self::Error> {
        with_timeout(
            Duration::from_millis(crate::config::sensors::I2C_TIMEOUT_MS),
            async {
                let mut bus = self.0.lock().await;
                AsyncI2c::transaction(&mut *bus, address, ops)
                    .await
                    .map_err(BusError::Hal)
            },
        )
        .await
        .map_err(|_| BusError::Timeout)?
    }
}

/// Diagnostic bus scan: 1-byte read from each 7-bit address. Returns ACKing addresses.
pub async fn scan(device: &mut Device) -> heapless::Vec<u8, 16> {
    let mut found = heapless::Vec::new();
    for address in 0x08..0x78u8 {
        let mut byte = [0u8];
        if AsyncI2c::read(device, address, &mut byte).await.is_ok() && found.push(address).is_err()
        {
            break;
        }
    }
    found
}
