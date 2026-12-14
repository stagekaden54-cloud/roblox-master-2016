//! Studworks LAN game server.
//!
//! ```text
//! cargo run -p studworks-game-server -- 0.0.0.0:7777
//! ```

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use studworks_net_proto::{ClientMessage, ServerMessage, Session, WireEnvelope};
use studworks_net_transport::{listen, send_server, FrameReader, TransportError};
use studworks_player_system::PlayerId;
use tokio::sync::{mpsc, Mutex};

#[derive(Clone)]
struct Shared {
    session: Arc<Mutex<Session>>,
    /// Outbound fan-out: each connection registers a sender for server messages.
    peers: Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<ServerMessage>>>>,
    next_conn: Arc<Mutex<u64>>,
}

#[tokio::main]
async fn main() {
    let bind: SocketAddr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0.0.0.0:7777".into())
        .parse()
        .expect("bind address host:port");

    let endpoint = listen(bind).expect("listen");
    println!("studworks game-server listening on {bind} (QUIC)");

    let shared = Shared {
        session: Arc::new(Mutex::new(Session::new())),
        peers: Arc::new(Mutex::new(HashMap::new())),
        next_conn: Arc::new(Mutex::new(1)),
    };

    while let Some(connecting) = endpoint.accept().await {
        let shared = shared.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_connection(shared, connecting).await {
                eprintln!("connection error: {e}");
            }
        });
    }
}

async fn handle_connection(
    shared: Shared,
    connecting: quinn::Incoming,
) -> Result<(), TransportError> {
    let connection = connecting.await?;
    let remote = connection.remote_address();
    println!("accepted {remote}");

    let (mut send, mut recv) = connection.accept_bi().await?;
    let conn_id = {
        let mut n = shared.next_conn.lock().await;
        let id = *n;
        *n += 1;
        id
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMessage>();
    shared.peers.lock().await.insert(conn_id, tx);

    // Writer task: server -> this client
    let mut writer_send = send;
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if send_server(&mut writer_send, msg).await.is_err() {
                break;
            }
        }
    });

    let mut reader = FrameReader::new();
    let mut bound_player: Option<PlayerId> = None;

    loop {
        match reader.next_envelope(&mut recv).await? {
            None => break,
            Some(WireEnvelope::Server(_)) => {
                // Clients must not send server envelopes.
                continue;
            }
            Some(WireEnvelope::Client(msg)) => {
                let player = match (&bound_player, &msg) {
                    (Some(id), _) => *id,
                    (None, ClientMessage::Join { player_id, .. }) => *player_id,
                    (None, _) => {
                        eprintln!("{remote}: message before Join ignored");
                        continue;
                    }
                };

                let outbound = {
                    let mut session = shared.session.lock().await;
                    session.handle(player, msg.clone());
                    if matches!(msg, ClientMessage::Join { .. }) {
                        bound_player = Some(player);
                    }
                    if matches!(msg, ClientMessage::Leave) {
                        bound_player = None;
                    }
                    session.drain_outbound()
                };

                let peers = shared.peers.lock().await;
                for (target, server_msg) in outbound {
                    match target {
                        None => {
                            for peer_tx in peers.values() {
                                let _ = peer_tx.send(server_msg.clone());
                            }
                        }
                        Some(pid) => {
                            // Directed messages go to the connection that claimed that player.
                            // For LAN MVP, send directed traffic to this connection when it matches.
                            if bound_player == Some(pid) {
                                if let Some(peer_tx) = peers.get(&conn_id) {
                                    let _ = peer_tx.send(server_msg);
                                }
                            } else {
                                // Also try all peers (simple MVP).
                                for peer_tx in peers.values() {
                                    let _ = peer_tx.send(server_msg.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    shared.peers.lock().await.remove(&conn_id);
    if let Some(player) = bound_player {
        let mut session = shared.session.lock().await;
        session.handle(player, ClientMessage::Leave);
        let outbound = session.drain_outbound();
        let peers = shared.peers.lock().await;
        for (_, msg) in outbound {
            for peer_tx in peers.values() {
                let _ = peer_tx.send(msg.clone());
            }
        }
    }

    writer.abort();
    println!("closed {remote}");
    Ok(())
}
