mod games;
mod table;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use serde::Deserialize;
use tokio::sync::watch;

use table::{Op, Table};

struct App {
    table: Mutex<Table>,
    /// Bumped on every change so each connection sends its player a new snapshot.
    changed: watch::Sender<u64>,
    key: String,
}

impl App {
    fn update<T>(&self, f: impl FnOnce(&mut Table) -> T) -> T {
        let out = f(&mut self.table.lock().expect("table lock"));
        self.changed.send_modify(|v| *v += 1);
        out
    }
}

#[derive(Deserialize)]
struct Join {
    token: String,
    name: String,
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // Only people with the link (and so the key) can join.
    let key = format!("{:016x}", rand::random::<u64>());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let host = if args.iter().any(|a| a == "--lan") { "0.0.0.0" } else { "127.0.0.1" };
    let port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3000u16);

    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    println!("Open the table: http://localhost:{port}/?key={key}");
    println!("Friends use the same ?key=... after your tunnel or network address (see README).");

    let app = Arc::new(App { table: Mutex::new(Table::new()), changed: watch::Sender::new(0), key });
    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("../static/index.html")) }))
        .route("/ws", get(upgrade))
        .with_state(app);
    axum::serve(listener, router).await
}

async fn upgrade(
    ws: WebSocketUpgrade,
    Query(query): Query<HashMap<String, String>>,
    State(app): State<Arc<App>>,
) -> impl IntoResponse {
    if query.get("key") != Some(&app.key) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(4096).on_upgrade(move |socket| play(socket, app)).into_response()
}

async fn play(mut socket: WebSocket, app: Arc<App>) {
    let Some(Ok(Message::Text(first))) = socket.recv().await else { return };
    let Ok(join) = serde_json::from_str::<Join>(&first) else { return };
    let Some(seat) = app.update(|t| t.join(&join.token, &join.name)) else {
        let _ = socket.send(Message::text(r#"{"error":"The table is full."}"#)).await;
        return;
    };

    let mut changed = app.changed.subscribe();
    changed.mark_changed();
    // Proxies and tunnels drop connections that stay silent while people think.
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    loop {
        tokio::select! {
            _ = ping.tick() => {
                if socket.send(Message::Ping(Default::default())).await.is_err() { break }
            }
            result = changed.changed() => {
                if result.is_err() { break }
                let view = app.table.lock().expect("table lock").view(seat).to_string();
                if socket.send(Message::text(view)).await.is_err() { break }
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(op) = serde_json::from_str::<Op>(&text) {
                        app.update(|t| t.apply(seat, op));
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => break,
            }
        }
    }
    app.update(|t| t.leave(seat));
}
