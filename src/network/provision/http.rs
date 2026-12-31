//! Minimal bounded HTTP/1.1 provisioning server, accessible only on the AP.
//! POSTs require a local Host, a form body and a non-simple header (no CORS).
use super::scan::Scanner;
use dcleaning::wifi_credentials::{Credentials, Record};
use embassy_net::{tcp::TcpSocket, Stack};
use embassy_time::{with_timeout, Duration, Timer};
use esp_radio::wifi::WifiController;

const PAGE: &str = include_str!("portal.html");
const DIAGNOSTICS_PAGE: &str = include_str!("diagnostics.html");
const MAX_REQUEST: usize = 2048;
const MAX_BODY: usize = 512;

fn decode_field<const N: usize>(field: &[u8]) -> Option<heapless::String<N>> {
    fn hex(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let mut bytes = heapless::Vec::<u8, N>::new();
    let mut i = 0;
    while i < field.len() {
        let byte = match field[i] {
            b'+' => b' ',
            b'%' => {
                let a = hex(*field.get(i + 1)?)?;
                let b = hex(*field.get(i + 2)?)?;
                i += 2;
                a * 16 + b
            }
            b => b,
        };
        bytes.push(byte).ok()?;
        i += 1;
    }
    let mut out = heapless::String::new();
    out.push_str(core::str::from_utf8(&bytes).ok()?).ok()?;
    Some(out)
}
fn form(body: &[u8]) -> Option<Credentials> {
    let mut ssid = None;
    let mut password = None;
    for field in body.split(|b| *b == b'&') {
        let i = field.iter().position(|b| *b == b'=')?;
        match &field[..i] {
            b"ssid" if ssid.is_none() => ssid = Some(decode_field::<32>(&field[i + 1..])?),
            b"password" if password.is_none() => {
                password = Some(decode_field::<63>(&field[i + 1..])?)
            }
            _ => return None,
        }
    }
    Credentials::new(ssid?.as_str(), password?.as_str())
}

/// Setup-page bench pulse: `left`/`right` in -100..=100 percent (capped by
/// MAX_DUTY_PERCENT), `blower` 0/1, `ms` lease length (capped by MAX_LEASE_MS).
fn bench(body: &[u8]) -> Result<(), &'static str> {
    const BAD: &str = "Invalid request";
    let (mut left, mut right, mut blower, mut ms) = (0i8, 0i8, false, 0u16);
    for field in body.split(|b| *b == b'&') {
        let i = field.iter().position(|b| *b == b'=').ok_or(BAD)?;
        let value = core::str::from_utf8(&field[i + 1..]).map_err(|_| BAD)?;
        match &field[..i] {
            b"left" => left = value.parse().map_err(|_| BAD)?,
            b"right" => right = value.parse().map_err(|_| BAD)?,
            b"blower" => blower = value == "1",
            b"ms" => ms = value.parse().map_err(|_| BAD)?,
            _ => return Err(BAD),
        }
    }
    if crate::actuators::control::start_setup(left, right, blower, ms) {
        Ok(())
    } else {
        Err("Rejected: busy, cooling down, driver fault, or values out of range")
    }
}

async fn write_all(socket: &mut TcpSocket<'_>, mut bytes: &[u8]) -> Result<(), ()> {
    while !bytes.is_empty() {
        let n = socket.write(bytes).await.map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        bytes = &bytes[n..];
    }
    Ok(())
}

async fn respond(
    socket: &mut TcpSocket<'_>,
    status: &str,
    kind: &str,
    body: &str,
) -> Result<(), ()> {
    use core::fmt::Write;
    let mut header = heapless::String::<512>::new();
    write!(header, "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'\r\n\r\n", status,kind,body.len()).map_err(|_| ())?;
    write_all(socket, header.as_bytes()).await?;
    write_all(socket, body.as_bytes()).await
}

async fn request(
    socket: &mut TcpSocket<'_>,
    record: &Record,
    controller: &mut WifiController<'static>,
    scanner: &mut Scanner,
) -> Result<bool, ()> {
    let mut bytes = [0; MAX_REQUEST];
    let mut used = 0;
    let end = loop {
        if let Some(i) = bytes[..used].windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if used == bytes.len() {
            return Err(());
        }
        let n = socket.read(&mut bytes[used..]).await.map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        used += n;
    };

    let (method, path, host, content, form_type, guard) = {
        let header = core::str::from_utf8(&bytes[..end]).map_err(|_| ())?;
        let mut lines = header.split("\r\n");
        let first = lines.next().ok_or(())?;
        let mut parts = first.split_ascii_whitespace();

        let method = heapless::String::<8>::try_from(parts.next().ok_or(())?).map_err(|_| ())?;

        let path = heapless::String::<32>::try_from(parts.next().ok_or(())?).map_err(|_| ())?;

        let mut host = false;
        let mut content = None;
        let mut form_type = false;
        let mut guard = false;

        for line in lines.filter(|s| !s.is_empty()) {
            let (key, value) = line.split_once(':').ok_or(())?;
            let value = value.trim();

            if key.eq_ignore_ascii_case("host") {
                host = matches!(
                    value,
                    "192.168.4.1" | "192.168.4.1:80" | "dcleaner" | "dcleaner:80"
                );
            } else if key.eq_ignore_ascii_case("content-length") {
                if content.is_some() {
                    return Err(());
                }
                content = Some(value.parse::<usize>().map_err(|_| ())?);
            } else if key.eq_ignore_ascii_case("transfer-encoding") {
                return Err(());
            } else if key.eq_ignore_ascii_case("content-type") {
                form_type = value == "application/x-www-form-urlencoded;charset=UTF-8"
                    || value == "application/x-www-form-urlencoded";
            } else if key.eq_ignore_ascii_case("x-dcleaner-setup") {
                guard = value == "1";
            }
        }

        (method, path, host, content, form_type, guard)
    };

    if method == "GET" {
        if host && guard && path == "/api/sensors" {
            use core::fmt::Write;
            let mut bits = heapless::String::<3>::new();
            write!(bits, "{}", crate::config::sensors::profile()).map_err(|_| ())?;
            respond(socket, "200 OK", "application/json", &bits).await?;
            return Ok(false);
        }
        if path == "/api/diagnostics" {
            if !host || !guard {
                respond(socket, "403 Forbidden", "text/plain", "Not allowed").await?;
            } else {
                let snapshot = super::diagnostics::snapshot(record, scanner);
                let mut json = [0u8; 4096];
                let n = serde_json_core::to_slice(&snapshot, &mut json).map_err(|_| ())?;
                let body = core::str::from_utf8(&json[..n]).map_err(|_| ())?;
                respond(socket, "200 OK", "application/json", body).await?;
            }
            return Ok(false);
        }
        if host && path == "/diagnostics" {
            respond(
                socket,
                "200 OK",
                "text/html; charset=utf-8",
                DIAGNOSTICS_PAGE,
            )
            .await?;
            return Ok(false);
        }
        if host && path == "/api/scan" && guard {
            match scanner.refresh(controller).await {
                Ok(networks) => {
                    // 16 names of at most 32 bytes, plus escaped JSON and metadata.
                    let mut json = [0u8; 4096];
                    let n = serde_json_core::to_slice(&networks, &mut json).map_err(|_| ())?;
                    let body = core::str::from_utf8(&json[..n]).map_err(|_| ())?;
                    respond(socket, "200 OK", "application/json", body).await?;
                }
                Err(reason) => {
                    respond(socket, "503 Service Unavailable", "text/plain", reason).await?
                }
            }
            return Ok(false);
        }
        if path == "/api/scan" {
            respond(socket, "403 Forbidden", "text/plain", "Not allowed").await?;
            return Ok(false);
        }
        if host && path == "/favicon.ico" {
            respond(socket, "404 Not Found", "text/plain", "").await?;
            return Ok(false);
        }
        if !host || path != "/" {
            write_all(socket,b"HTTP/1.1 302 Found\r\nLocation: http://192.168.4.1/\r\nContent-Length: 0\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n").await?;
        } else {
            respond(socket, "200 OK", "text/html; charset=utf-8", PAGE).await?;
        }
        return Ok(false);
    }
    if method != "POST"
        || !matches!(
            path.as_str(),
            "/api/wifi" | "/api/cancel" | "/api/bench" | "/api/sensors"
        )
        || !host
        || !form_type
        || !guard
    {
        respond(socket, "403 Forbidden", "text/plain", "Not allowed").await?;
        return Ok(false);
    }
    let cancel = path == "/api/cancel";
    let is_bench = path == "/api/bench";
    // `path` borrows the request buffer, which the body read below mutates.
    let is_sensors = path == "/api/sensors";
    let len = content
        .or(if cancel { Some(0) } else { None })
        .filter(|n| *n <= MAX_BODY && end + *n <= MAX_REQUEST)
        .ok_or(())?;
    while used < end + len {
        let n = socket
            .read(&mut bytes[used..end + len])
            .await
            .map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        used += n;
    }
    if is_bench {
        match bench(&bytes[end..end + len]) {
            Ok(()) => respond(socket, "200 OK", "text/plain", "Started").await?,
            Err(reason) => respond(socket, "409 Conflict", "text/plain", reason).await?,
        }
        return Ok(false);
    }
    let mut next = record.clone();
    if is_sensors {
        let Some(bits) = core::str::from_utf8(&bytes[end..end + len])
            .ok()
            .and_then(|s| s.strip_prefix("bits="))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|b| *b < 16)
        else {
            respond(
                socket,
                "400 Bad Request",
                "text/plain",
                "Invalid sensor profile",
            )
            .await?;
            return Ok(false);
        };
        if crate::actuators::control::current().is_some() {
            respond(socket, "409 Conflict", "text/plain", "Stop the test first").await?;
            return Ok(false);
        }
        next.sensors = Some(bits);
        next.setup = true;
    } else if cancel {
        if len != 0 || next.confirmed.is_none() {
            respond(
                socket,
                "400 Bad Request",
                "text/plain",
                "No previous network",
            )
            .await?;
            return Ok(false);
        }
        next.pending = None;
    } else {
        let Some(candidate) = form(&bytes[end..end + len]) else {
            respond(
                socket,
                "400 Bad Request",
                "text/plain",
                "Invalid credentials",
            )
            .await?;
            return Ok(false);
        };
        next.pending = Some(candidate);
    }
    if !is_sensors {
        next.setup = false;
    }
    if !super::save(next).await {
        respond(
            socket,
            "503 Service Unavailable",
            "text/plain",
            "Storage unavailable",
        )
        .await?;
        return Ok(false);
    }
    // Once durably saved, reboot even if the client disconnected.
    let _ = with_timeout(
        Duration::from_secs(2),
        respond(socket, "200 OK", "text/plain", "Saved"),
    )
    .await;
    Ok(true)
}

pub async fn run(
    stack: Stack<'static>,
    record: Record,
    controller: &mut WifiController<'static>,
    scan_available: bool,
) {
    let mut scanner = Scanner::new(scan_available);
    let mut rx = [0; 2048];
    let mut tx = [0; 2048];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    loop {
        if socket.accept(80).await.is_err() {
            Timer::after_millis(100).await;
            continue;
        }
        let saved = matches!(
            with_timeout(
                Duration::from_secs(20),
                request(&mut socket, &record, controller, &mut scanner)
            )
            .await,
            Ok(Ok(true))
        );
        socket.close();
        let _ = with_timeout(Duration::from_secs(2), socket.flush()).await;
        socket.abort();
        if saved {
            return;
        }
    }
}
