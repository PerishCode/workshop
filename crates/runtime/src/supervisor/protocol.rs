use crate::{AgentSessionInfo, RuntimeEvent, SpawnSpec};
use serde::{Deserialize, Serialize};
use std::io;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use workshop_core::AgentId;

pub const PROTOCOL_VERSION: u32 = 5;

#[derive(Clone, Debug)]
pub enum Decoded {
    Frame(Frame),
    Invalid { id: Option<u64>, message: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Frame {
    Hello {
        protocol_version: u32,
        since_seq: u64,
        #[serde(default)]
        capabilities: Vec<String>,
    },
    Welcome {
        protocol_version: u32,
        host_pid: u32,
        last_seq: u64,
        active_agents: Vec<AgentSessionInfo>,
        #[serde(default)]
        capabilities: Vec<String>,
    },
    Request {
        id: u64,
        payload: Request,
    },
    Reply {
        id: u64,
        result: ReplyPayload,
    },
    Event {
        seq: u64,
        event: RuntimeEvent,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Request {
    SpawnAgent {
        spec: Box<SpawnSpec>,
    },
    Prompt {
        agent_id: AgentId,
        text: String,
        steer: bool,
    },
    Cancel {
        agent_id: AgentId,
    },
    StopAgent {
        agent_id: AgentId,
    },
    ActiveAgents,
    ShutdownHost,
    Drain,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReplyPayload {
    Ok,
    Session { info: AgentSessionInfo },
    Agents { agents: Vec<AgentSessionInfo> },
    Error { kind: String, message: String },
}

pub fn encode_kind(kind: io::ErrorKind) -> String {
    match kind {
        io::ErrorKind::AlreadyExists => "already_exists",
        io::ErrorKind::BrokenPipe => "broken_pipe",
        io::ErrorKind::TimedOut => "timed_out",
        io::ErrorKind::InvalidInput => "invalid_input",
        io::ErrorKind::NotFound => "not_found",
        io::ErrorKind::ConnectionRefused => "connection_refused",
        _ => "other",
    }
    .into()
}

pub fn decode_kind(raw: &str) -> io::ErrorKind {
    match raw {
        "already_exists" => io::ErrorKind::AlreadyExists,
        "broken_pipe" => io::ErrorKind::BrokenPipe,
        "timed_out" => io::ErrorKind::TimedOut,
        "invalid_input" => io::ErrorKind::InvalidInput,
        "not_found" => io::ErrorKind::NotFound,
        "connection_refused" => io::ErrorKind::ConnectionRefused,
        _ => io::ErrorKind::Other,
    }
}

pub fn error_reply(err: &io::Error) -> ReplyPayload {
    ReplyPayload::Error {
        kind: encode_kind(err.kind()),
        message: err.to_string(),
    }
}

pub async fn write_frame<W: AsyncWrite + Unpin>(writer: &mut W, frame: &Frame) -> io::Result<()> {
    let mut line = serde_json::to_vec(frame)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await
}

pub async fn read_decoded<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    line: &mut String,
) -> io::Result<Option<Decoded>> {
    line.clear();
    let bytes = reader.read_line(line).await?;
    if bytes == 0 {
        return Ok(None);
    }
    let trimmed = line.trim_end_matches(['\r', '\n']);
    match serde_json::from_str::<Frame>(trimmed) {
        Ok(frame) => Ok(Some(Decoded::Frame(frame))),
        Err(err) => {
            let id = serde_json::from_str::<serde_json::Value>(trimmed)
                .ok()
                .and_then(|v| v.get("id").and_then(|id| id.as_u64()));
            Ok(Some(Decoded::Invalid {
                id,
                message: err.to_string(),
            }))
        }
    }
}

pub async fn read_frame<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    line: &mut String,
) -> io::Result<Option<Frame>> {
    match read_decoded(reader, line).await? {
        None => Ok(None),
        Some(Decoded::Frame(frame)) => Ok(Some(frame)),
        Some(Decoded::Invalid { message, .. }) => {
            Err(io::Error::new(io::ErrorKind::InvalidData, message))
        }
    }
}
