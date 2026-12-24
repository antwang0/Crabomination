//! How one player tells another where to join: a lobby's short code, and the
//! invite that carries the server's address with it, so nobody types an IP.
//!
//! - **Lobby code** (`K7QF2`): the server makes one per lobby. Enough on its
//!   own for someone who is already on that server.
//! - **Invite** (`4MX2D-9TQWB-K7QF2`): the server's IPv4 address and port,
//!   then the lobby code. A server known by another kind of address (a name,
//!   IPv6, `wss://`) is spelled out instead: `play.example.com:7777/K7QF2`.
//!
//! The port in an invite is the server's TCP one. A browser connects to the
//! next port up ([`browser_addr`]), where a server listens for browsers by
//! default (`CRAB_WS_BIND`).

use std::net::{Ipv4Addr, SocketAddrV4};

/// The digits of a code: no `0`/`O`, `1`/`I`/`L` or `U`, so it survives being
/// read aloud.
const DIGITS: &[u8; 30] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Digits in a lobby code: 24 million of them.
pub const LOBBY_CODE_LEN: usize = 5;

/// Digits an IPv4 address and port take: 30^10 > 2^48.
const ADDR_LEN: usize = 10;

/// The lobby code for `seed` (any random number).
pub fn lobby_code(seed: u64) -> String {
    digits(seed % 30u64.pow(LOBBY_CODE_LEN as u32), LOBBY_CODE_LEN)
}

fn digits(mut n: u64, len: usize) -> String {
    let mut out = vec![DIGITS[0]; len];
    for d in out.iter_mut().rev() {
        *d = DIGITS[(n % 30) as usize];
        n /= 30;
    }
    String::from_utf8(out).expect("ASCII digits")
}

fn value(digits: &str) -> Option<u64> {
    digits.bytes().try_fold(0u64, |n, b| {
        let d = DIGITS.iter().position(|d| *d == b)? as u64;
        n.checked_mul(30)?.checked_add(d)
    })
}

/// `typed` as a code is written: upper case, without the dashes and spaces
/// people put in. `None` if anything else is in it.
fn normalize(typed: &str) -> Option<String> {
    let code: String =
        typed.chars().filter(|c| !matches!(c, '-' | ' ')).map(|c| c.to_ascii_uppercase()).collect();
    code.bytes().all(|b| DIGITS.contains(&b)).then_some(code)
}

/// A lobby code as the server compares it.
pub fn normalize_lobby_code(typed: &str) -> Option<String> {
    normalize(typed.trim()).filter(|c| c.len() == LOBBY_CODE_LEN)
}

/// The invite to lobby `code` on the server at `addr`, the address the
/// inviting client reached it by (its TCP one).
pub fn invite(addr: &str, code: &str) -> String {
    match addr.parse::<SocketAddrV4>() {
        Ok(v4) => {
            let n = u64::from(u32::from(*v4.ip())) << 16 | u64::from(v4.port());
            let a = digits(n, ADDR_LEN);
            format!("{}-{}-{code}", &a[..5], &a[5..])
        }
        Err(_) => format!("{addr}/{code}"),
    }
}

/// What someone typed or pasted into the join field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinTarget {
    /// A lobby on the server the client already knows.
    Code(String),
    /// A lobby on the server whose TCP address is `addr`.
    Invite { addr: String, code: String },
    /// A server: its lobby list.
    Server(String),
}

/// Read a join field: an invite, a lobby code, or a server address.
pub fn parse(typed: &str) -> Option<JoinTarget> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    if let Some(code) = normalize(typed) {
        if code.len() == LOBBY_CODE_LEN {
            return Some(JoinTarget::Code(code));
        }
        if code.len() == ADDR_LEN + LOBBY_CODE_LEN {
            let (addr, code) = code.split_at(ADDR_LEN);
            let n = value(addr).filter(|n| *n < 1 << 48)?;
            let addr = SocketAddrV4::new(Ipv4Addr::from((n >> 16) as u32), n as u16);
            return Some(JoinTarget::Invite { addr: addr.to_string(), code: code.into() });
        }
    }
    if let Some((addr, code)) = typed.rsplit_once('/')
        && let Some(code) = normalize_lobby_code(code)
        && !addr.is_empty()
        && !addr.ends_with('/')
    {
        return Some(JoinTarget::Invite { addr: addr.into(), code });
    }
    Some(JoinTarget::Server(typed.into()))
}

/// Where a browser finds the server whose TCP address is `addr`: the next
/// port up. An address with a scheme (`wss://`) is a browser's already.
pub fn browser_addr(addr: &str) -> String {
    shift_port(addr, 1)
}

/// The other way: the TCP address of the server a browser reaches at `addr`.
pub fn server_addr(addr: &str) -> String {
    shift_port(addr, -1)
}

fn shift_port(addr: &str, by: i16) -> String {
    let shifted = addr.rsplit_once(':').filter(|_| !addr.contains("://")).and_then(|(host, port)| {
        let port = port.parse::<u16>().ok()?.checked_add_signed(by)?;
        Some(format!("{host}:{port}"))
    });
    shifted.unwrap_or_else(|| addr.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invite_survives_the_trip_however_it_is_typed() {
        for addr in ["127.0.0.1:7777", "255.255.255.255:65535", "0.0.0.0:0", "192.168.1.20:7780"] {
            let code = lobby_code(987_654_321_123);
            let text = invite(addr, &code);
            assert_eq!(text.len(), 17, "three groups of five: {text}");
            let want = JoinTarget::Invite { addr: addr.into(), code };
            for typed in [text.clone(), text.to_lowercase(), text.replace('-', " "), format!("  {} ", text.replace('-', ""))] {
                assert_eq!(parse(&typed), Some(want.clone()), "{typed:?}");
            }
        }
    }

    #[test]
    fn an_address_that_is_not_ipv4_is_spelled_out() {
        for addr in ["play.example.com:7777", "[::1]:7777", "wss://play.example.com"] {
            let text = invite(addr, "K7QF2");
            assert_eq!(text, format!("{addr}/K7QF2"));
            assert_eq!(parse(&text), Some(JoinTarget::Invite { addr: addr.into(), code: "K7QF2".into() }));
        }
    }

    #[test]
    fn a_join_field_also_takes_a_bare_code_or_an_address() {
        assert_eq!(parse(" k7-qf2"), Some(JoinTarget::Code("K7QF2".into())));
        for addr in ["127.0.0.1:7777", "ws://play.example.com", "play.example.com:7777", "wss://a.example/play"] {
            assert_eq!(parse(addr), Some(JoinTarget::Server(addr.into())));
        }
        assert_eq!(parse("   "), None);
        // Fifteen digits past the last address and port.
        assert_eq!(parse("ZZZZZ-ZZZZZ-K7QF2"), None);
    }

    #[test]
    fn a_browser_uses_the_next_port_up() {
        for (tcp, ws) in [
            ("10.0.0.2:7777", "10.0.0.2:7778"),
            ("play.example.com:7777", "play.example.com:7778"),
            ("[::1]:7777", "[::1]:7778"),
            ("wss://play.example.com:443", "wss://play.example.com:443"),
        ] {
            assert_eq!(browser_addr(tcp), ws);
            assert_eq!(server_addr(ws), tcp);
        }
        assert_eq!(browser_addr("10.0.0.2:65535"), "10.0.0.2:65535");
    }
}
