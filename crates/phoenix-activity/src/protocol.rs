use std::io::{self, BufRead, Read};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_MESSAGE: usize = 256 * 1024;
pub const MAX_LINE: usize = 6 * MAX_MESSAGE;
const BURST: f64 = 120.0;
const PER_SECOND: f64 = 60.0;

pub const HANDSHAKE: u8 = 0;
pub const FRAME: u8 = 1;
pub const CLOSE: u8 = 2;
pub const HELLO: u8 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rpc(pub u8, pub Value);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Launch {
    pub app_id: u64,
    pub instance_id: String,
    pub launch_id: String,
    pub location_id: String,
    pub channel_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<u64>,
    pub frame_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_ticket: Option<String>,
    #[serde(default)]
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    Open(Launch),
    Rpc { message: Rpc },
    Close,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Opened { sandboxed: bool },
    Rpc { message: Rpc },
    Closed,
    Error { reason: String },
}

pub fn parse_rpc(text: &str) -> Option<Rpc> {
    if text.len() > MAX_MESSAGE {
        return None;
    }
    serde_json::from_str::<Rpc>(text).ok().filter(|m| m.0 <= HELLO)
}

pub fn parse_command(line: &str) -> Option<Command> {
    let command = serde_json::from_str(line).ok()?;
    match &command {
        Command::Rpc { message } if message.0 > HELLO => None,
        _ => Some(command),
    }
}

pub fn read_line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    if reader.take(MAX_LINE as u64 + 1).read_line(&mut line)? == 0 {
        return Ok(None);
    }
    if line.len() > MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    Ok(Some(line))
}

pub struct Budget {
    left: f64,
    last: Instant,
}

impl Budget {
    pub fn new(now: Instant) -> Self {
        Self { left: BURST, last: now }
    }

    pub fn allow(&mut self, now: Instant) -> bool {
        self.left = (self.left + now.saturating_duration_since(self.last).as_secs_f64() * PER_SECOND).min(BURST);
        self.last = now;
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn messages_are_opcode_and_data_pairs() {
        assert_eq!(parse_rpc(r#"[0,{"v":1}]"#), Some(Rpc(HANDSHAKE, serde_json::json!({"v": 1}))));
        assert_eq!(parse_rpc("[4,{}]"), None);
        assert_eq!(parse_rpc("{}"), None);
        assert_eq!(parse_rpc(&format!("[1,\"{}\"]", "a".repeat(MAX_MESSAGE))), None);
        assert_eq!(parse_command(r#"{"type":"close"}"#), Some(Command::Close));
        assert_eq!(parse_command(r#"{"type":"rpc","message":[9,{}]}"#), None);
    }

    #[test]
    fn long_lines_are_refused() {
        let mut short: &[u8] = b"abc\n";
        assert_eq!(read_line(&mut short).unwrap().as_deref(), Some("abc\n"));
        assert_eq!(read_line(&mut short).unwrap(), None);
        let long = vec![b'a'; MAX_LINE + 10];
        assert!(read_line(&mut long.as_slice()).is_err());
    }

    #[test]
    fn accepted_messages_fit_on_an_event_line() {
        for item in ["\"a\"", "1e15", "9E15"] {
            let count = (MAX_MESSAGE - 16) / (item.len() + 1);
            let text = format!("[1,[{}]]", vec![item; count].join(","));
            let message = parse_rpc(&text).unwrap();
            let line = serde_json::to_string(&Event::Rpc { message }).unwrap() + "\n";
            assert_eq!(read_line(&mut line.as_bytes()).unwrap(), Some(line));
        }
        let text = format!("[1,\"{}\"]", "a".repeat(MAX_MESSAGE - 6));
        let line = serde_json::to_string(&Event::Rpc { message: parse_rpc(&text).unwrap() }).unwrap() + "\n";
        assert!(line.len() > MAX_MESSAGE);
        assert!(read_line(&mut line.as_bytes()).unwrap().is_some());
    }

    #[test]
    fn rate_is_bounded() {
        let start = Instant::now();
        let mut budget = Budget::new(start);
        assert_eq!((0..500).filter(|_| budget.allow(start)).count(), BURST as usize);
        let later = start + Duration::from_secs(1);
        assert_eq!((0..500).filter(|_| budget.allow(later)).count(), PER_SECOND as usize);
    }
}
