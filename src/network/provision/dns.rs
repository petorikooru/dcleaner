//! Captive DNS: respond to ordinary IPv4 queries only, with the AP address.
//! HTTPS and mDNS are not intercepted.
use embassy_net::{
    udp::{PacketMetadata, UdpSocket},
    Stack,
};

fn answer(query: &[u8], response: &mut [u8; 512]) -> Option<usize> {
    if query.len() < 17 || query[2] & 0xf8 != 0 || query[4..6] != [0, 1] {
        return None;
    }
    let mut n = 12;
    loop {
        let len = usize::from(*query.get(n)?);
        n += 1;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None;
        }
        n = n.checked_add(len)?;
        if n > 255 + 12 {
            return None;
        }
    }
    let typ = query.get(n..n + 4)?;
    n += 4;
    let ipv4 = typ == [0, 1, 0, 1];
    response[..n].copy_from_slice(&query[..n]);
    response[2] = 0x81;
    response[3] = 0x80;
    response[6..12].fill(0);
    if ipv4 {
        response[7] = 1;
        response[n..n + 16]
            .copy_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 5, 0, 4, 192, 168, 4, 1]);
        n += 16;
    }
    Some(n)
}

#[embassy_executor::task]
pub async fn run(stack: Stack<'static>) {
    let mut rx_meta = [PacketMetadata::EMPTY; 2];
    let mut tx_meta = [PacketMetadata::EMPTY; 2];
    let mut rx = [0; 1024];
    let mut tx = [0; 1024];
    let mut socket = UdpSocket::new(stack, &mut rx_meta, &mut rx, &mut tx_meta, &mut tx);
    if socket.bind(53).is_err() {
        esp_println::println!("Setup DNS bind failed");
        return;
    }
    let mut query = [0; 512];
    let mut response = [0; 512];
    loop {
        if let Ok((n, peer)) = socket.recv_from(&mut query).await {
            if let Some(n) = answer(&query[..n], &mut response) {
                if socket.send_to(&response[..n], peer.endpoint).await.is_err() {
                    esp_println::println!("Setup DNS send failed");
                }
            }
        }
    }
}
