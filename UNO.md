# Uno R3 wheel bridge
This replaces the ESP LEDC driver. Existing bench, navigation and manual
permissions are unchanged (enabled on 68164d8). The blower stays on GPIO5
and sensors on I2C0 GPIO14/13. GPIO47, 21, 40 and 39 are released.

Disconnect the old ESP-to-driver wires. With motor power isolated, upload
arduino/MotorBridge/MotorBridge.ino to an ATmega328P Uno R3. Connect grounds.
Use a bidirectional open-drain I2C level translator with separate 3.3 V and
5 V pull-ups. GPIO38 (old IN1) goes to A4/SDA through the translator.
GPIO45 (old IN2) goes to A5/SCL through the translator.

IMPORTANT: GPIO45 selects VDD_SPI on strap-sensitive ESP32-S3 hardware.
Verify the module's flash/PSRAM supply and eFuse settings before connecting.
If sensitive, isolate ALL SCL pull-ups including the ESP-side pull-up through
reset/strap sampling, or reassign motor_scl to a verified unused non-strap
pin before wiring. A normal level shifter alone does not solve strapping.
Never put 5 V on ESP GPIOs.

Uno D9/D10 -> DRV8833 AIN1/AIN2, D3/D11 -> BIN1/BIN2. Verify the actual
breakout accepts Uno logic levels. This assumes nSLEEP is externally enabled
and nFAULT unavailable. Fit input pull-downs for resets, an independent
motor power cutoff and a suitably rated separate motor supply. No physical
fault or speed feedback. PWM is stock Uno analogWrite, approximately 490 Hz.

Boot the Uno first. Build the ESP with the existing ESP toolchain, no
drv8833 feature flags. If the checkout lacks Cargo target/link configuration:
cargo +esp rustc --release --bin dcleaning --target xtensa-esp32s3-none-elf -Z build-std=core,alloc -- -C link-arg=-Tlinkall.x
Supply linkall.x only once. Do not flash until board settings are checked.

I2C1 at 100 kHz, address 0x2A. Each write/read exchanges six bytes:
D3 hex, sequence, signed left and right percentages, lifetime in ms, CRC-8
(poly 07, init 00, no reflection or final XOR). Uno echoes accepted frames.
STOP uses zero duties and lifetime and resynchronizes sequence. Only identical
active duty pairs can renew. Loss of refresh expires after at most 75 ms
nominally. Uno watchdog nominally resets after 250 ms of a stalled loop.
ESP latches a link failure and blocks idle confirmation until reset.
After a fault isolate motor power, fix wiring, restart Uno then ESP.
Verify with motor power disconnected: initial zero PWM, accepted commands,
STOP, link removal, reset and expired leases. Then test wheels lifted with
a cutoff. Timing, motor current and actual stopping require bench validation.
