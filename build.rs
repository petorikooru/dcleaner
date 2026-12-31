//! Host-side credential loading. Never print dotenv parse errors with values.

use std::{env, fs, path::PathBuf};

const KEYS: [&str; 9] = [
    "WIFI_SSID",
    "WIFI_PASSWORD",
    "MQTT_BROKER",
    "MQTT_USER",
    "MQTT_PASSWORD",
    "MQTT_CA_CERT",
    "MQTT_TOPIC",
    "OTA_PUBLIC_KEY",
    "WIFI_SETUP_PASSWORD",
];

fn main() -> Result<(), &'static str> {
    println!("cargo:rerun-if-changed=.env");
    for key in KEYS {
        println!("cargo:rerun-if-env-changed={key}");
    }

    let root = env::var_os("CARGO_MANIFEST_DIR").ok_or("Missing Cargo manifest directory")?;
    let path = PathBuf::from(&root).join(".env");
    let mut values: [Option<String>; KEYS.len()] = std::array::from_fn(|_| None);

    if path.try_exists().map_err(|_| "Cannot access .env")? {
        let entries = dotenvy::from_filename_iter(&path).map_err(|_| "Cannot open .env")?;
        for entry in entries {
            let (key, value) = entry.map_err(|_| "Invalid .env syntax")?;
            if let Some(index) = KEYS.iter().position(|candidate| *candidate == key) {
                // First occurrence wins, matching dotenvy's standard behavior.
                if values[index].is_none() {
                    values[index] = Some(value);
                }
            }
        }
    }

    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("Missing OUT_DIR")?);
    let mut ca = Vec::new();
    for (key, fallback) in KEYS.into_iter().zip(values) {
        let value = match env::var(key) {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => fallback,
            Err(env::VarError::NotUnicode(_)) => {
                return Err("Invalid credential environment encoding")
            }
        };

        if let Some(value) = value {
            // Prevent multiline values from injecting Cargo instructions.
            if value.contains(['\r', '\n', '\0']) {
                return Err("Configuration must be single-line text");
            }
            if key == "MQTT_CA_CERT" {
                let cert = PathBuf::from(&root).join(value);
                if cert.to_str().is_none_or(|p| p.contains(['\r', '\n'])) {
                    return Err("Invalid MQTT CA certificate path");
                }
                println!("cargo:rerun-if-changed={}", cert.display());
                ca = fs::read(cert).map_err(|_| "Cannot read MQTT CA certificate")?;
                if ca.is_empty() || ca.len() > 16_384 {
                    return Err("MQTT CA certificate must be a nonempty DER file (max 16 KiB)");
                }
            } else {
                println!("cargo:rustc-env={key}={value}");
            }
        }
    }
    fs::write(output.join("mqtt-ca.der"), ca).map_err(|_| "Cannot stage MQTT CA")?;
    Ok(())
}
