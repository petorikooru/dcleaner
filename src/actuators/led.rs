//! WS2812 driver and independent steady status indicator task.

use embassy_time::Timer;
use esp_hal::{
    gpio::Level,
    rmt::{Channel, PulseCode, Tx},
    Async,
};
use dcleaning::led_fsm::{transition, Indicator, LedEvent, LedState};

use crate::{
    config::system::{indicator_rgb, LED_RETRY_MS},
    system::supervisor::{Health, LED_HEALTH, LED_INDICATOR},
};

// 80 MHz RMT clock: each tick is 12.5 ns.
// WS2812: 0 = 0.4 us high + 0.85 us low;
//         1 = 0.8 us high + 0.45 us low.
fn frame([red, green, blue]: [u8; 3]) -> [PulseCode; 26] {
    let mut pulses = [PulseCode::end_marker(); 26];
    for (byte_index, byte) in [green, red, blue].into_iter().enumerate() {
        for bit in 0..8 {
            let one = byte & (0x80 >> bit) != 0;
            let (high, low) = if one { (64, 36) } else { (32, 68) };

            pulses[byte_index * 8 + bit] = PulseCode::new(Level::High, high, Level::Low, low);
        }
    }

    // 400 us low latch/reset, within the 15-bit duration limit per half.
    pulses[24] = PulseCode::new(Level::Low, 16_000, Level::Low, 16_000);
    pulses
}

/// Owns the RMT transmitter for its entire lifetime; no peripheral sharing.
#[embassy_executor::task]
pub async fn run(mut channel: Channel<'static, Async, Tx>) {
    let mut state = LedState::Pending;
    let mut requested = Indicator::Boot;

    loop {
        let event = match state {
            LedState::Fault => {
                Timer::after_millis(LED_RETRY_MS).await;
                requested = Indicator::Error;
                LedEvent::Retry
            }
            LedState::Holding => {
                requested = LED_INDICATOR.wait().await;
                LedEvent::Requested
            }
            LedState::Pending => {
                match channel.transmit(&frame(indicator_rgb(requested))).await {
                    Ok(()) => {
                        LED_HEALTH.signal(Health::Operational);
                        LedEvent::Sent
                    }
                    Err(error) => {
                        esp_println::println!("LED RMT transmission failed: {:?}", error);
                        LED_HEALTH.signal(Health::Degraded);
                        LedEvent::Failed
                    }
                }
            }
        };
        state = match transition(state, event) {
            Ok(next) => next,
            Err(_) => {
                LED_HEALTH.signal(Health::Degraded);
                esp_println::println!("LED invalid state transition");
                LedState::Fault
            }
        };
    }
}
