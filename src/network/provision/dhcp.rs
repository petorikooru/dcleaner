//! Single-client DHCP for the isolated setup AP. No Internet routing.
use embassy_net::{
    udp::{PacketMetadata, UdpSocket},
    IpEndpoint, Ipv4Address, Stack,
};

const CLIENT: [u8; 4] = [192, 168, 4, 2];
const SERVER: [u8; 4] = [192, 168, 4, 1];

fn option(buf: &mut [u8], pos: &mut usize, kind: u8, value: &[u8]) {
    buf[*pos] = kind;
    buf[*pos + 1] = value.len() as u8;
    buf[*pos + 2..*pos + 2 + value.len()].copy_from_slice(value);
    *pos += 2 + value.len();
}

fn reply(request: &[u8], response: &mut [u8; 576]) -> Option<usize> {
    if request.len() < 240 || request[0..3] != [1, 1, 6] || request[236..240] != [99, 130, 83, 99] {
        return None;
    }
    let mut kind = 0;
    let mut requested = None;
    let mut server = None;
    let mut i = 240;
    while i < request.len() {
        let code = request[i];
        i += 1;
        if code == 255 {
            break;
        }
        if code == 0 {
            continue;
        }
        let size = usize::from(*request.get(i)?);
        i += 1;
        let value = request.get(i..i + size)?;
        i += size;
        match (code, size) {
            (53, 1) => kind = value[0],
            (50, 4) => requested = Some(value),
            (54, 4) => server = Some(value),
            _ => {}
        }
    }
    if server.is_some_and(|s| s != SERVER) {
        return None;
    }
    let message = match kind {
        1 => 2, // offer
        3 => {
            let address = requested.unwrap_or(&request[12..16]);
            if address == CLIENT {
                5
            } else {
                6
            } // ACK / NAK
        }
        _ => return None,
    };
    response.fill(0);
    response[..240].copy_from_slice(&request[..240]);
    response[0] = 2;
    response[8..12].fill(0);
    response[12..28].fill(0);
    response[28..].get_mut(16..208)?.fill(0);
    if message != 6 {
        response[16..20].copy_from_slice(&CLIENT);
    }
    response[20..24].copy_from_slice(&SERVER);
    let mut pos = 240;
    option(response, &mut pos, 53, &[message]);
    option(response, &mut pos, 54, &SERVER);
    if message != 6 {
        option(response, &mut pos, 51, &600u32.to_be_bytes());
        option(response, &mut pos, 1, &[255, 255, 255, 0]);
        option(response, &mut pos, 3, &SERVER);
        option(response, &mut pos, 6, &SERVER);
    }
    response[pos] = 255;
    Some((pos + 1).max(300))
}

#[embassy_executor::task]
pub async fn run(stack: Stack<'static>) {
    let mut rx_meta = [PacketMetadata::EMPTY; 2];
    let mut tx_meta = [PacketMetadata::EMPTY; 2];
    let mut rx = [0; 1152];
    let mut tx = [0; 1152];
    let mut socket = UdpSocket::new(stack, &mut rx_meta, &mut rx, &mut tx_meta, &mut tx);
    if socket.bind(67).is_err() {
        esp_println::println!("Setup DHCP bind failed");
        return;
    }
    let mut request = [0; 576];
    let mut response = [0; 576];
    loop {
        if let Ok((n, peer)) = socket.recv_from(&mut request).await {
            if peer.endpoint.port != 68 {
                continue;
            }
            if let Some(n) = reply(&request[..n], &mut response) {
                if socket
                    .send_to(
                        &response[..n],
                        IpEndpoint::new(Ipv4Address::BROADCAST.into(), 68),
                    )
                    .await
                    .is_err()
                {
                    esp_println::println!("Setup DHCP send failed");
                }
            }
        }
    }
}
