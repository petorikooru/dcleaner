# Manual drive commissioning • firmware base 174c606

1. Disconnect motor power. Upload arduino/MotorBridge/MotorBridge.ino first.
   Then build and flash the matching ESP firmware and install the companion
   app. Boot the Uno before the ESP. A previous Uno rejects D4 commands.
2. Enable MPU6050 in setup for feedback. Keep the chassis stationary through
   gyro calibration. Check that clockwise rotation reduces raw yaw with
   RIGHT_YAW_SIGN = -1. Confirm motor polarity with wheels supported and
   cutoff accessible. Do not continue if correction increases drift.
3. Check fresh status, battery at least 13.2 V, clear interlocks, front
   distance at least 250 mm, and no motor fault. Take over, then set Drive
   and Turn. The app stores each locally. Release to stop before adjusting.
   If the robot stays still, release immediately. Check supply voltage under
   load, current limits and PWM, then adjust by 1–2 points. Avoid stalled motors.
4. Start on a clear, level, enclosed floor with a physical cutoff. Check
   short forward and reverse holds, left and right, release, focus loss and
   network loss. Verify yaw and gyro direction first. No cliff protection
   is implied. Do not use an unattended test or rely on MQTT as emergency stop.

## Control

Manual base duty is 40–60%, default 45%. No wheel encoders are available
for linear speed regulation. Straight driving holds the initial relative
yaw, including through ±180°. Turns regulate signed gyro Z while held,
not a fixed angle. Turn target is 45 + 3 × (duty − 40) degrees/s. This
uncalibrated mapping is a request, not a measured performance claim.
IMU disabled means ramped open-loop PWM. Enabled but invalid IMU stops drive.

In src/domain/steering.rs, HEADING uses degrees and RATE uses degrees/s.
Gains are P, I, D. The measured sample interval drives integration and
filtered derivative feedback. Trim is limited to ±10 duty points and integral
to ±3. Each wheel is constrained to 40–60% for normal slider settings.
At the lower bound the controller cannot reduce turn duty further. If a
target is unreachable, measure loaded gyro rate at each duty and adjust
the mapping in both firmware and Android. Tune one loop at a time, starting
with I and D at zero and low P. Increase P gradually, add damping if needed,
then small I for steady bias. Stop for oscillation, overheating or brownout.

The original lease stores the requested command, so renewals do not reset
the controller. I²C D4 carries corrected manual duty with the existing CRC,
sequence and timeout. The Uno permits changes of at most two duty points
per wheel per update and rejects a reversal or mode change without STOP.
D3 remains the fixed-duty bench and navigation protocol. Status shows
requested duty, not corrected PWM. Automatic cleaning has separate 20/18%
settings and trajectory timing, unchanged pending braking-distance tests.

Run cargo +stable test --lib --target x86_64-unknown-linux-gnu on a configured
host. Test the Android project with ./gradlew :app:testDebugUnitTest :app:assembleDebug.
