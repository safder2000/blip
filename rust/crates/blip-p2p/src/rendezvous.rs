//! The rendezvous: a Supabase Realtime channel per team room (Phoenix protocol over a WebSocket).
//! Presence lists who's here; broadcast carries sealed blobs. The service sees the room id (a hash
//! of the team key), sizes and IP addresses, never what's inside the boxes.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug)]
pub enum Event {
    Joined,
    /// presence: pet ids that joined / left
    Here(Vec<String>),
    Left(Vec<String>),
    /// a broadcast from another pet: (event name, payload)
    Got(String, Value),
    Closed(String),
}

pub struct Rendezvous {
    tx: mpsc::UnboundedSender<String>,
    topic: String,
}

impl Rendezvous {
    /// Join `realtime:blip-<room>` and track presence as `pid`. Events arrive on the receiver.
    pub async fn join(url: &str, key: &str, room: &str, pid: &str) -> Result<(Rendezvous, mpsc::UnboundedReceiver<Event>), String> {
        let ws_url = format!("{}/realtime/v1/websocket?apikey={key}&vsn=1.0.0", url.trim_end_matches('/').replacen("https://", "wss://", 1));
        let (ws, _) = tokio_tungstenite::connect_async(ws_url).await.map_err(|e| format!("rendezvous: {e}"))?;
        let (mut sink, mut stream) = ws.split();
        let topic = format!("realtime:blip-{room}");
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        let (ev_tx, ev_rx) = mpsc::unbounded_channel::<Event>();

        // writer + heartbeat
        tokio::spawn(async move {
            let mut beat = tokio::time::interval(Duration::from_secs(25));
            let mut n: u64 = 1000;
            loop {
                tokio::select! {
                    m = out_rx.recv() => match m {
                        Some(m) => if sink.send(Message::Text(m)).await.is_err() { return },
                        None => return,
                    },
                    _ = beat.tick() => {
                        n += 1;
                        let hb = json!({"topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": n.to_string()});
                        if sink.send(Message::Text(hb.to_string())).await.is_err() { return }
                    }
                }
            }
        });
        // reader
        {
            let (topic, me, ev_tx, out_tx) = (topic.clone(), pid.to_string(), ev_tx.clone(), out_tx.clone());
            tokio::spawn(async move {
                while let Some(m) = stream.next().await {
                    let text = match m {
                        Ok(Message::Text(t)) => t,
                        Ok(Message::Close(c)) => {
                            let _ = ev_tx.send(Event::Closed(format!("{c:?}")));
                            return;
                        }
                        Ok(_) => continue,
                        Err(e) => {
                            let _ = ev_tx.send(Event::Closed(e.to_string()));
                            return;
                        }
                    };
                    let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                    if v["topic"] != topic.as_str() {
                        continue;
                    }
                    let p = &v["payload"];
                    match v["event"].as_str().unwrap_or("") {
                        "phx_reply" if v["ref"] == "1" => {
                            if p["status"] == "ok" {
                                let track = json!({"topic": topic, "event": "presence", "ref": "2", "join_ref": "1",
                                    "payload": {"type": "presence", "event": "track", "payload": {"pid": me}}});
                                let _ = out_tx.send(track.to_string());
                                let _ = ev_tx.send(Event::Joined);
                            } else {
                                let _ = ev_tx.send(Event::Closed(format!("join refused: {p}")));
                            }
                        }
                        "presence_state" => {
                            let ids: Vec<String> = p.as_object().map(|o| o.keys().filter(|k| **k != me).cloned().collect()).unwrap_or_default();
                            let _ = ev_tx.send(Event::Here(ids));
                        }
                        "presence_diff" => {
                            let keys = |k: &str| -> Vec<String> { p[k].as_object().map(|o| o.keys().filter(|x| **x != me).cloned().collect()).unwrap_or_default() };
                            let (j, l) = (keys("joins"), keys("leaves"));
                            if !j.is_empty() {
                                let _ = ev_tx.send(Event::Here(j));
                            }
                            if !l.is_empty() {
                                let _ = ev_tx.send(Event::Left(l));
                            }
                        }
                        "broadcast" => {
                            let _ = ev_tx.send(Event::Got(p["event"].as_str().unwrap_or("").to_string(), p["payload"].clone()));
                        }
                        "phx_error" | "phx_close" => {
                            let _ = ev_tx.send(Event::Closed(format!("channel {}", v["event"])));
                        }
                        _ => {}
                    }
                }
                let _ = ev_tx.send(Event::Closed("connection ended".into()));
            });
        }
        let join = json!({"topic": topic, "event": "phx_join", "ref": "1", "join_ref": "1",
            "payload": {"config": {"broadcast": {"self": false}, "presence": {"key": pid}, "private": false}}});
        out_tx.send(join.to_string()).map_err(|e| e.to_string())?;
        Ok((Rendezvous { tx: out_tx, topic }, ev_rx))
    }

    /// Send to everyone else in the room.
    pub fn broadcast(&self, event: &str, payload: Value) {
        let m = json!({"topic": self.topic, "event": "broadcast", "ref": null, "join_ref": "1",
            "payload": {"type": "broadcast", "event": event, "payload": payload}});
        let _ = self.tx.send(m.to_string());
    }
}
