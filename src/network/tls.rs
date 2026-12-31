//! Adapters between the existing Embassy TCP driver and MbedTLS.
//! Software crypto deliberately avoids a second HAL version.

use core::convert::Infallible;
use embassy_net::tcp::TcpSocket;
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
use rand_chacha::ChaCha20Rng;
use rand_core::{TryCryptoRng, TryRng};
use rand_core_06::{RngCore, SeedableRng};

pub struct Socket<'a>(pub TcpSocket<'a>);

impl ErrorType for Socket<'_> {
    type Error = ErrorKind;
}

impl Read for Socket<'_> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        self.0
            .read(buf)
            .await
            .map_err(|_| ErrorKind::ConnectionReset)
    }
}

impl Write for Socket<'_> {
    async fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        self.0
            .write(buf)
            .await
            .map_err(|_| ErrorKind::ConnectionReset)
    }

    async fn flush(&mut self) -> Result<(), Self::Error> {
        self.0.flush().await.map_err(|_| ErrorKind::ConnectionReset)
    }
}

/// Seed only while the ESP radio is active; Wi-Fi supplies hardware entropy.
/// The CSPRNG remains valid during transient Wi-Fi disconnects.
pub struct SessionRng(ChaCha20Rng);

impl SessionRng {
    pub fn new() -> Self {
        let mut seed = [0; 32];
        for chunk in seed.chunks_exact_mut(4) {
            chunk.copy_from_slice(&esp_hal::rng::Rng::new().random().to_le_bytes());
        }
        Self(ChaCha20Rng::from_seed(seed))
    }
}

impl TryRng for SessionRng {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(self.0.next_u32())
    }
    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(self.0.next_u64())
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        self.0.fill_bytes(dst);
        Ok(())
    }
}

impl TryCryptoRng for SessionRng {}
