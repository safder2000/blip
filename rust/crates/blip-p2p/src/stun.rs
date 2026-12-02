//! A STUN binding request (RFC 5389), just enough to learn our public ip:port.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use tokio::net::UdpSocket;

const MAGIC: u32 = 0x2112_A442;

pub fn request(txid: &[u8; 12]) -> Vec<u8> {
    let mut m = Vec::with_capacity(20);
    m.extend_from_slice(&0x0001u16.to_be_bytes()); // binding request
    m.extend_from_slice(&0u16.to_be_bytes()); // no attributes
    m.extend_from_slice(&MAGIC.to_be_bytes());
    m.extend_from_slice(txid);
    m
}

/// The XOR-MAPPED-ADDRESS (or plain MAPPED-ADDRESS) of a binding success for `txid`.
pub fn parse(buf: &[u8], txid: &[u8; 12]) -> Option<SocketAddr> {
    if buf.len() < 20 || u16::from_be_bytes([buf[0], buf[1]]) != 0x0101 || buf[4..8] != MAGIC.to_be_bytes() || &buf[8..20] != txid {
        return None;
    }
    let len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    let attrs = buf.get(20..20 + len)?;
    let mut i = 0;
    let mut plain = None;
    while i + 4 <= attrs.len() {
        let typ = u16::from_be_bytes([attrs[i], attrs[i + 1]]);
        let alen = u16::from_be_bytes([attrs[i + 2], attrs[i + 3]]) as usize;
        let v = attrs.get(i + 4..i + 4 + alen)?;
        if (typ == 0x0020 || typ == 0x0001) && v.len() >= 8 {
            let xor = typ == 0x0020;
            let port = u16::from_be_bytes([v[2], v[3]]) ^ if xor { (MAGIC >> 16) as u16 } else { 0 };
            let ip = match v[1] {
                1 => {
                    let raw = u32::from_be_bytes([v[4], v[5], v[6], v[7]]) ^ if xor { MAGIC } else { 0 };
                    IpAddr::V4(Ipv4Addr::from(raw))
                }
                2 if v.len() >= 20 => {
                    let mut b = [0u8; 16];
                    b.copy_from_slice(&v[4..20]);
                    if xor {
                        let mut k = MAGIC.to_be_bytes().to_vec();
                        k.extend_from_slice(txid);
                        for (x, y) in b.iter_mut().zip(k) {
                            *x ^= y;
                        }
                    }
                    IpAddr::V6(Ipv6Addr::from(b))
                }
                _ => return None,
            };
            let a = SocketAddr::new(ip, port);
            if xor {
                return Some(a);
            }
            plain = Some(a);
        }
        i += 4 + alen.div_ceil(4) * 4;
    }
    plain
}

/// Ask each server in turn (2 tries each); the first answer wins.
pub async fn public_addr(sock: &UdpSocket, servers: &[&str]) -> Option<SocketAddr> {
    for server in servers {
        let Ok(mut addrs) = tokio::net::lookup_host(server).await else { continue };
        let Some(to) = addrs.find(|a| a.is_ipv4()) else { continue };
        for _ in 0..2 {
            let mut txid = [0u8; 12];
            getrandom::getrandom(&mut txid).ok()?;
            if sock.send_to(&request(&txid), to).await.is_err() {
                break;
            }
            let mut buf = [0u8; 512];
            let deadline = tokio::time::Instant::now() + Duration::from_millis(1500);
            while let Ok(Ok((n, from))) = tokio::time::timeout_at(deadline, sock.recv_from(&mut buf)).await {
                if from == to {
                    if let Some(a) = parse(&buf[..n], &txid) {
                        return Some(a);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xor_mapped_address() {
        let txid = [7u8; 12];
        // 203.0.113.5:40000, XOR-encoded
        let port = 40000u16 ^ 0x2112;
        let ip = u32::from(Ipv4Addr::new(203, 0, 113, 5)) ^ MAGIC;
        let mut attr = vec![0x00, 0x20, 0x00, 0x08, 0x00, 0x01];
        attr.extend_from_slice(&port.to_be_bytes());
        attr.extend_from_slice(&ip.to_be_bytes());
        let mut m = vec![0x01, 0x01];
        m.extend_from_slice(&(attr.len() as u16).to_be_bytes());
        m.extend_from_slice(&MAGIC.to_be_bytes());
        m.extend_from_slice(&txid);
        m.extend_from_slice(&attr);
        assert_eq!(parse(&m, &txid), Some("203.0.113.5:40000".parse().unwrap()));
        assert_eq!(parse(&m, &[8u8; 12]), None);
    }
}
