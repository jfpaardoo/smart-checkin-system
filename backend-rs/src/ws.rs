use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use rand::RngCore;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        RwLock,
    },
    time::{Duration, Instant},
};
use tokio::sync::broadcast;

use crate::{routes::users::fetch_user_by_username, security::auth::authenticate_token, AppState};

const TICKET_TTL: Duration = Duration::from_secs(60);
const MAX_PENDING_TICKETS: usize = 10_000;
const BROADCAST_CAPACITY: usize = 256;

#[derive(Debug, Clone)]
pub struct BrokerEvent {
    pub destination: String,
    pub body: String,
    pub content_type: &'static str,
}

#[derive(Debug, Clone)]
struct TicketItem {
    username: String,
    expires_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WsPrincipal {
    username: String,
    is_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StompFrame {
    command: String,
    headers: HashMap<String, String>,
    #[allow(dead_code)]
    body: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsTicketResponse {
    pub ticket: String,
    pub expires_in: u64,
}

#[derive(Debug)]
pub struct WsBroker {
    tickets: RwLock<HashMap<String, TicketItem>>,
    tx: broadcast::Sender<BrokerEvent>,
    next_msg_id: AtomicU64,
}

impl Default for WsBroker {
    fn default() -> Self {
        Self::new()
    }
}

impl WsBroker {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            tickets: RwLock::new(HashMap::new()),
            tx,
            next_msg_id: AtomicU64::new(1),
        }
    }

    pub fn generate_ticket(&self, username: &str) -> String {
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let ticket = URL_SAFE_NO_PAD.encode(bytes);

        if let Ok(mut guard) = self.tickets.write() {
            let now = Instant::now();
            guard.retain(|_, item| item.expires_at > now);
            if guard.len() >= MAX_PENDING_TICKETS {
                guard.clear();
            }
            guard.insert(
                ticket.clone(),
                TicketItem {
                    username: username.to_string(),
                    expires_at: now + TICKET_TTL,
                },
            );
        }

        ticket
    }

    pub fn validate_and_consume_ticket(&self, ticket: &str) -> Option<String> {
        let trimmed = ticket.trim();
        if trimmed.is_empty() {
            return None;
        }
        let item = self.tickets.write().ok()?.remove(trimmed)?;
        if Instant::now() > item.expires_at {
            return None;
        }
        Some(item.username)
    }

    pub fn publish_text(&self, destination: &str, body: &str) {
        let _ = self.tx.send(BrokerEvent {
            destination: destination.to_string(),
            body: body.to_string(),
            content_type: "text/plain;charset=utf-8",
        });
    }

    pub fn publish_json(&self, destination: &str, payload: &Value) {
        let _ = self.tx.send(BrokerEvent {
            destination: destination.to_string(),
            body: payload.to_string(),
            content_type: "application/json",
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BrokerEvent> {
        self.tx.subscribe()
    }

    fn next_message_id(&self) -> u64 {
        self.next_msg_id.fetch_add(1, Ordering::Relaxed)
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ws/ticket", post(request_ticket))
        .route("/ws", get(ws_upgrade))
}

async fn request_ticket(
    State(state): State<AppState>,
    user: crate::security::auth::AuthUser,
) -> Json<WsTicketResponse> {
    let ticket = state.ws.generate_ticket(&user.username);
    Json(WsTicketResponse {
        ticket,
        expires_in: TICKET_TTL.as_secs(),
    })
}

async fn ws_upgrade(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.protocols(["v12.stomp", "v11.stomp", "v10.stomp"])
        .on_upgrade(move |socket| handle_stomp_socket(socket, state))
}

pub fn spawn_totp_broadcaster(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        let mut last_token: Option<String> = None;

        loop {
            interval.tick().await;
            let Ok(current) = state.qr_totp.current_token(None) else {
                continue;
            };
            if last_token.as_deref() != Some(current.as_str()) {
                last_token = Some(current);
                state.ws.publish_json(
                    "/topic/totp",
                    &json!({
                        "event": "TOTP_TICK",
                        "timestamp": Utc::now().timestamp_millis(),
                    }),
                );
            }
        }
    });
}

async fn handle_stomp_socket(mut socket: WebSocket, state: AppState) {
    let mut rx = state.ws.subscribe();
    let mut principal: Option<WsPrincipal> = None;
    let mut subscriptions: HashMap<String, String> = HashMap::new();
    let mut buffer = String::new();

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(msg)) = incoming else {
                    break;
                };
                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Binary(b) => match String::from_utf8(b.to_vec()) {
                        Ok(s) => s,
                        Err(_) => continue,
                    },
                    Message::Close(_) => break,
                    Message::Ping(_) | Message::Pong(_) => continue,
                };
                buffer.push_str(&text);
                let frames = drain_stomp_frames(&mut buffer);
                for frame in frames {
                    if !process_stomp_frame(frame, &state, &mut socket, &mut principal, &mut subscriptions).await {
                        return;
                    }
                }
            }
            evt = rx.recv() => {
                let Ok(event) = evt else {
                    continue;
                };
                let matching_ids: Vec<String> = subscriptions
                    .iter()
                    .filter(|(_, dest)| *dest == &event.destination)
                    .map(|(id, _)| id.clone())
                    .collect();

                for sub_id in matching_ids {
                    let msg_id = state.ws.next_message_id();
                    let raw = format_stomp_message(&sub_id, msg_id, &event);
                    if socket.send(Message::Text(raw.into())).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

async fn process_stomp_frame(
    frame: StompFrame,
    state: &AppState,
    socket: &mut WebSocket,
    principal: &mut Option<WsPrincipal>,
    subscriptions: &mut HashMap<String, String>,
) -> bool {
    match frame.command.as_str() {
        "CONNECT" | "STOMP" => {
            *principal = authenticate_stomp_connect(state, &frame.headers).await;
            let connected = "CONNECTED\nversion:1.2\nheart-beat:0,0\n\n\0".to_string();
            socket.send(Message::Text(connected.into())).await.is_ok()
        }
        "SUBSCRIBE" => {
            let dest = frame
                .headers
                .get("destination")
                .map(String::as_str)
                .unwrap_or("");
            if let Err(err_msg) = authorize_subscription(principal.as_ref(), dest) {
                let err_frame = format!("ERROR\nmessage:{err_msg}\n\n{err_msg}\0");
                let _ = socket.send(Message::Text(err_frame.into())).await;
                let _ = socket.send(Message::Close(None)).await;
                return false;
            }
            if let Some(id) = frame.headers.get("id") {
                subscriptions.insert(id.clone(), dest.to_string());
            }
            true
        }
        "UNSUBSCRIBE" => {
            if let Some(id) = frame.headers.get("id") {
                subscriptions.remove(id);
            }
            true
        }
        "DISCONNECT" => {
            if let Some(receipt) = frame.headers.get("receipt") {
                let ack = format!("RECEIPT\nreceipt-id:{receipt}\n\n\0");
                let _ = socket.send(Message::Text(ack.into())).await;
            }
            let _ = socket.send(Message::Close(None)).await;
            false
        }
        _ => true,
    }
}

async fn authenticate_stomp_connect(
    state: &AppState,
    headers: &HashMap<String, String>,
) -> Option<WsPrincipal> {
    let ticket = headers
        .get("X-WS-Ticket")
        .or_else(|| headers.get("x-ws-ticket"))
        .or_else(|| headers.get("ticket"));

    if let Some(raw_ticket) = ticket {
        if let Some(username) = state.ws.validate_and_consume_ticket(raw_ticket) {
            if let Ok(Some(user)) = fetch_user_by_username(&state.pool, &username).await {
                let is_admin = user
                    .authority
                    .as_ref()
                    .is_some_and(|a| a.authority.eq_ignore_ascii_case("ADMIN"));
                return Some(WsPrincipal { username, is_admin });
            }
        }
    }

    let auth_header = headers
        .get("Authorization")
        .or_else(|| headers.get("authorization"))
        .and_then(|v| v.strip_prefix("Bearer "));
    let jwt = auth_header.or_else(|| headers.get("token").map(String::as_str));

    if let Some(token) = jwt {
        if let Ok(auth_user) = authenticate_token(state, token).await {
            let is_admin = auth_user.has_role("ADMIN");
            return Some(WsPrincipal {
                username: auth_user.username,
                is_admin,
            });
        }
    }

    None
}

fn authorize_subscription(
    principal: Option<&WsPrincipal>,
    destination: &str,
) -> Result<(), String> {
    let dest = destination.trim();
    if dest.is_empty() {
        return Ok(());
    }
    let Some(user) = principal else {
        return Err(format!(
            "Autenticación requerida para suscribirse al canal: {dest}"
        ));
    };

    let admin_only = dest.starts_with("/topic/audit")
        || dest.starts_with("/topic/users")
        || dest.starts_with("/topic/alerts")
        || dest.starts_with("/topic/statistics");
    if admin_only && !user.is_admin {
        return Err(format!(
            "Acceso no autorizado al canal administrativo: {dest}"
        ));
    }

    if let Some(rest) = dest.strip_prefix("/topic/notifications/") {
        let target = rest.split('/').next().unwrap_or("").trim();
        if !user.username.eq_ignore_ascii_case(target) && !user.is_admin {
            return Err(format!(
                "Acceso no autorizado a las notificaciones privadas de: {target}"
            ));
        }
    }

    Ok(())
}

fn drain_stomp_frames(buffer: &mut String) -> Vec<StompFrame> {
    let mut frames = Vec::new();
    while let Some(pos) = buffer.find('\0') {
        let raw_frame = buffer[..pos].to_string();
        buffer.drain(..=pos);
        if let Some(frame) = parse_stomp_frame(&raw_frame) {
            frames.push(frame);
        }
    }
    // Evita acumulación infinita de heartbeats "\n" / "\r\n" cuando no hay '\0' pendiente
    if buffer.bytes().all(|b| b == b'\n' || b == b'\r') {
        buffer.clear();
    }
    frames
}

fn parse_stomp_frame(raw: &str) -> Option<StompFrame> {
    let trimmed = raw.trim_start_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return None;
    }

    let (head, body) = if let Some(idx) = trimmed.find("\r\n\r\n") {
        (&trimmed[..idx], &trimmed[idx + 4..])
    } else if let Some(idx) = trimmed.find("\n\n") {
        (&trimmed[..idx], &trimmed[idx + 2..])
    } else {
        (trimmed, "")
    };

    let mut lines = head.lines();
    let command = lines.next()?.trim().to_ascii_uppercase();
    if command.is_empty() {
        return None;
    }

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    Some(StompFrame {
        command,
        headers,
        body: body.to_string(),
    })
}

fn format_stomp_message(sub_id: &str, msg_id: u64, event: &BrokerEvent) -> String {
    format!(
        "MESSAGE\nsubscription:{sub_id}\nmessage-id:msg-{msg_id}\ndestination:{}\ncontent-type:{}\n\n{}\0",
        event.destination, event.content_type, event.body
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws_ticket_is_single_use_and_rejects_replay() {
        let broker = WsBroker::new();
        let ticket = broker.generate_ticket("emp_user");
        assert!(!ticket.is_empty());
        assert_eq!(
            broker.validate_and_consume_ticket(&ticket).as_deref(),
            Some("emp_user")
        );
        // Un segundo consumo del mismo ticket debe ser rechazado
        assert!(broker.validate_and_consume_ticket(&ticket).is_none());
        assert!(broker.validate_and_consume_ticket("nonexistent").is_none());
    }

    #[test]
    fn parses_stomp_connect_and_subscribe_frames() {
        let mut buf = "\nCONNECT\nX-WS-Ticket: abc-123\naccept-version:1.2\n\n\0SUBSCRIBE\nid:sub-0\ndestination:/topic/totp\n\n\0".to_string();
        let frames = drain_stomp_frames(&mut buf);
        assert!(buf.is_empty());
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].command, "CONNECT");
        assert_eq!(
            frames[0].headers.get("X-WS-Ticket").map(String::as_str),
            Some("abc-123")
        );
        assert_eq!(frames[1].command, "SUBSCRIBE");
        assert_eq!(
            frames[1].headers.get("destination").map(String::as_str),
            Some("/topic/totp")
        );
    }

    #[test]
    fn enforces_sec07_topic_authorization_matrix() {
        let emp = WsPrincipal {
            username: "ana".to_string(),
            is_admin: false,
        };
        let admin = WsPrincipal {
            username: "root".to_string(),
            is_admin: true,
        };

        assert!(authorize_subscription(None, "/topic/totp").is_err());
        assert!(authorize_subscription(Some(&emp), "/topic/totp").is_ok());
        assert!(authorize_subscription(Some(&emp), "/topic/formations").is_ok());
        assert!(authorize_subscription(Some(&emp), "/topic/audit").is_err());
        assert!(authorize_subscription(Some(&emp), "/topic/users").is_err());
        assert!(authorize_subscription(Some(&emp), "/topic/alerts").is_err());
        assert!(authorize_subscription(Some(&emp), "/topic/statistics").is_err());
        assert!(authorize_subscription(Some(&emp), "/topic/notifications/ana").is_ok());
        assert!(authorize_subscription(Some(&emp), "/topic/notifications/pepe").is_err());

        assert!(authorize_subscription(Some(&admin), "/topic/audit").is_ok());
        assert!(authorize_subscription(Some(&admin), "/topic/notifications/pepe").is_ok());
    }
}
