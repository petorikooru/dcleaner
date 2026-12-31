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
On a link failure the ESP revokes the lease, sends only STOP and blocks idle
confirmation. After 5 good replies it clears the fault; motion needs a new
command. If it never recovers, isolate motor power and check the wiring.
Verify with motor power disconnected: initial zero PWM, accepted commands,
STOP, link removal, reset and expired leases. Then test wheels lifted with
a cutoff. Timing, motor current and actual stopping require bench validation.

## Selectable front range

Flash the updated Uno sketch first. Connect HC-SR04 VCC to regulated Uno
5 V, GND to common ground, TRIG to D4 and ECHO to D2 (INT0). Never wire
the 5 V echo to the ESP. D2/D4 are reserved even in VL mode. The Uno
triggers every 70 ms, captures both edges by interrupt and cancels a
missing echo after 30 ms. No pulseIn wait runs inside Wire callbacks.

Motor requests are unchanged. VL mode reads just the six-byte echo.
HC mode reads ten bytes in one transaction at 0x2A. Bytes 0–5 echo
the entire accepted frame, 6–7 hold unsigned millimetres little endian,
8 contains age in ms (255 invalid), 9 is CRC-8 over bytes 0–8 using
the same polynomial. Invalid range, no echo and age above 150 ms clear
the reading. CRC failure or bad echo of a command raises a motor fault.
An old Uno cannot supply HC mode. Test unplugged motors first, including
bad CRC, disconnected echo, a known flat target and the emergency cutoff.

## Setup and operation

Build defaults live in src/config/sensors.rs. The protected setup page
reads GET /api/sensors and posts bits=0..15 with the existing setup guard.
Bits 0–3 select HC instead of VL, enable BMP, enable MPU and hide optional
setup hints. DCW1 byte 9 stores 0x80 plus those bits under the existing
digest. Zero retains build defaults. An older firmware save can reset it.
Save hardware first. Rejoin the setup hotspot after reboot and select
Use previous network or save Wi-Fi. Wi-Fi changes preserve the sensor profile.
No active pulse is permitted during a profile change.

IMU off suppresses heading and autonomous cleaning. Manual mode still
requires range, battery and the configured lift policy. This branch ships
with TEST_DISABLE_IMU_LIFT_INTERLOCK=true and wheel switches off. There is
no pickup protection in that configuration. Use a contained level test area
and an independent cutoff. If IMU lift protection is required, keep MPU on.
Quiet mode only hides help text. Faults and stale data still block motion.

For the separate 0.8.0 Android project with the previous Uno UI patch,
run git apply /absolute/path/to/companion/manual-no-imu.diff from its root
and rebuild. The compatibility change allows manual commands only when the
firmware explicitly reports missing heading capability and a disabled IMU.
Enabled IMU failures still block driving. No change to the MQTT topic.
