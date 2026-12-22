//! Terminal-initiated copies and opt-in OSC 52 desktop text queries.
use super::{Client, HostModel, request};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

const MAX_COPY_BYTES: usize = 8 * 1024 * 1024;

/// One pending copy, replaced by a newer copy rather than accumulating terminal output.
/// Do not derive Debug: clipboard contents may be sensitive.
#[derive(Clone)]
pub struct ClipboardCopy {
    pub session: String,
    pub block: String,
    pub text: String,
}

pub fn is_copy(payload: &Value) -> bool {
    payload["creator_name"] == super::activity::TERMINAL
        && matches!(
            payload["name"].as_str(),
            Some("clipboard_written" | "selection_copied")
        )
}

/// Only the terminal the user is interacting with may change the clipboard. The UI
/// checks window focus again when it consumes the result, after any asynchronous read.
pub fn accepts(model: &HostModel, session: &str, block: &str) -> bool {
    model.visible
        && !model.clipboard_background
        && model.selected.as_deref() == Some(session)
        && model.focused() == Some(block)
        && (model.visible_windows.is_empty() || model.block_on_screen(session, block))
}

pub async fn read(control: &mut Client, session: &str, payload: &Value) -> Result<ClipboardCopy> {
    let block = payload["block_id"]
        .as_str()
        .context("Missing clipboard block")?;
    let body = &payload["payload"];
    let text = if let Some(text) = body["text"].as_str() {
        ensure!(
            text.len() <= MAX_COPY_BYTES,
            "Terminal copy exceeds the 8 MiB clipboard limit"
        );
        text.to_owned()
    } else {
        // Pin the result id on every request: never silently copy a newer result halfway
        // through this one. Offsets count UTF-8 bytes, not characters or JSON bytes.
        let id = body["id"]
            .as_u64()
            .filter(|id| *id != 0)
            .context("Missing clipboard copy id")?;
        if let Some(bytes) = body["bytes"].as_u64() {
            ensure!(
                bytes <= MAX_COPY_BYTES as u64,
                "Terminal copy exceeds the 8 MiB clipboard limit"
            );
        }
        let method = if payload["name"] == "clipboard_written" {
            "com.superlogical.terminal.clipboard_read"
        } else {
            "com.superlogical.terminal.blob_read"
        };
        let mut text = String::new();
        let mut total = None;
        loop {
            let value = request(
                control,
                method,
                json!({"session_id": session, "block_id": block,
                "args": {"id": id, "offset": text.len(), "max_bytes": 49152}}),
            )
            .await?;
            let part: rexrs::api::terminal::BlobReadResponse = serde_json::from_value(value)?;
            ensure!(part.id == id, "Clipboard copy changed while reading");
            ensure!(
                part.total >= 0 && part.total as u64 <= MAX_COPY_BYTES as u64,
                "Terminal copy exceeds the 8 MiB clipboard limit"
            );
            let size = part.total as usize;
            ensure!(
                total.is_none_or(|previous| previous == size),
                "Clipboard copy size changed while reading"
            );
            total = Some(size);
            ensure!(
                text.len() + part.data.len() <= size,
                "Clipboard copy exceeded its declared size"
            );
            ensure!(
                part.eof || !part.data.is_empty(),
                "Clipboard read made no progress"
            );
            text.push_str(&part.data);
            if part.eof {
                ensure!(
                    text.len() == size,
                    "Clipboard copy ended before all text arrived"
                );
                break text;
            }
        }
    };
    Ok(ClipboardCopy {
        session: session.into(),
        block: block.into(),
        text,
    })
}

use super::{Model, PaneShared};
use crate::terminal::Osc52;
use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

/// A single outstanding query, pinned to the terminal which produced it.
/// No Debug implementation: replies contain sensitive text.
pub struct Query {
    osc: Osc52,
    pane: Weak<Mutex<Model>>,
    session: String,
    block: String,
    epoch: u64,
    stream: u64,
    restore: u64,
    at: Instant,
}
pub struct Reply {
    query: Query,
    focus: u64,
    data: String,
}

pub(super) fn queue(shared: &PaneShared, osc: Osc52) {
    let mut m = shared.model.lock().expect("terminal model");
    if !m.connected
        || !m.control_connected
        || m.osc52_last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(100))
    {
        return;
    }
    let at = Instant::now();
    m.osc52_last = Some(at);
    m.osc52 = Some(Query {
        osc,
        pane: Arc::downgrade(&shared.model),
        session: m.session.clone(),
        block: m.block.clone(),
        epoch: m.control_epoch,
        stream: m.stream_epoch,
        restore: m.restore_generation,
        at,
    });
    let _ = shared.wake.try_send(());
}
impl Query {
    pub fn current(&self, host: &HostModel, focus: u64) -> bool {
        if !host.connected
            || host.connection_epoch != self.epoch
            || !host.window_focus.matches(focus)
            || !accepts(host, &self.session, &self.block)
            || self.at.elapsed() > Duration::from_millis(500)
        {
            return false;
        }
        host.terminals.get(&self.block).is_some_and(|term| {
            if !self.pane.ptr_eq(&Arc::downgrade(&term.model)) {
                return false;
            }
            let m = term.model.lock().expect("terminal model");
            m.connected
                && m.control_connected
                && m.control_epoch == self.epoch
                && m.stream_epoch == self.stream
                && m.restore_generation == self.restore
                && m.session == self.session
                && m.osc52_last == Some(self.at)
        })
    }
    pub fn reply(self, focus: u64, text: &str) -> Option<Reply> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        if text.len() > MAX_COPY_BYTES {
            return None;
        }
        let data = format!(
            "\x1b]52;{};{}{}",
            self.osc.target,
            STANDARD.encode(text),
            self.osc.end
        );
        Some(Reply {
            query: self,
            focus,
            data,
        })
    }
}
impl Reply {
    pub(super) fn request(self, host: &HostModel) -> Option<Value> {
        self.query.current(host,self.focus).then(||json!({"session_id":self.query.session,"block_id":self.query.block,"args":{"data":self.data}}))
    }
}
