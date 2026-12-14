//! Clean-room session protocol for Studworks.
//!
//! Server-authoritative movement: clients send bounded *inputs*; the session
//! applies them on a fixed tick and replicates transforms only to interested
//! observers (distance filter).

mod codec;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use studworks_engine_core::{Entity, Transform, World};
use studworks_player_system::{Player, PlayerDirectory, PlayerError, PlayerId};

pub use codec::{encode, try_decode, CodecError, WireEnvelope};

/// Default simulation rate (matches game-server tick).
pub const TICK_HZ: f32 = 20.0;
/// Horizontal move speed in studs/second.
pub const MOVE_SPEED: f32 = 16.0;
/// Only replicate transforms within this radius (studs).
pub const INTEREST_RADIUS: f32 = 120.0;
/// Max accepted Input messages per player per second.
pub const MAX_INPUTS_PER_SEC: u32 = 30;

/// Messages sent from a client toward the authoritative session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Join {
        player_id: PlayerId,
        username: String,
    },
    RequestCharacter,
    /// Bounded movement intent. Server owns the resulting transform.
    /// `move_x` / `move_z` are typically -1..=1; non-finite values are ignored.
    Input {
        move_x: f32,
        move_z: f32,
        jump: bool,
    },
    Leave,
}

/// Messages broadcast or directed from the session toward clients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    JoinAccepted {
        player_id: PlayerId,
    },
    JoinRejected {
        reason: JoinRejectReason,
    },
    CharacterSpawned {
        player_id: PlayerId,
        entity: Entity,
        transform: Transform,
    },
    CharacterDespawned {
        player_id: PlayerId,
        entity: Entity,
    },
    TransformUpdated {
        entity: Entity,
        transform: Transform,
    },
    PlayerLeft {
        player_id: PlayerId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinRejectReason {
    InvalidPlayerId,
    InvalidUsername,
    DuplicatePlayer,
}

impl From<PlayerError> for JoinRejectReason {
    fn from(value: PlayerError) -> Self {
        match value {
            PlayerError::InvalidId => JoinRejectReason::InvalidPlayerId,
            PlayerError::InvalidUsername => JoinRejectReason::InvalidUsername,
            PlayerError::DuplicatePlayer => JoinRejectReason::DuplicatePlayer,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct PlayerInput {
    move_x: f32,
    move_z: f32,
    jump: bool,
}

#[derive(Debug, Default)]
struct RateWindow {
    /// Inputs accepted in the current 1-second window.
    count: u32,
    /// Accumulated time in the current window.
    elapsed: f32,
}

/// In-process authoritative session.
#[derive(Debug)]
pub struct Session {
    world: World,
    players: PlayerDirectory,
    /// Latest input per player (overwritten each accept).
    inputs: HashMap<PlayerId, PlayerInput>,
    rates: HashMap<PlayerId, RateWindow>,
    outbound: Vec<(Option<PlayerId>, ServerMessage)>,
    interest_radius: f32,
    move_speed: f32,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            world: World::new(),
            players: PlayerDirectory::new(),
            inputs: HashMap::new(),
            rates: HashMap::new(),
            outbound: Vec::new(),
            interest_radius: INTEREST_RADIUS,
            move_speed: MOVE_SPEED,
        }
    }
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn players(&self) -> &PlayerDirectory {
        &self.players
    }

    /// Applies one client message and queues zero or more server messages.
    pub fn handle(&mut self, from: PlayerId, message: ClientMessage) {
        match message {
            ClientMessage::Join {
                player_id,
                username,
            } => self.handle_join(from, player_id, username),
            ClientMessage::RequestCharacter => self.handle_request_character(from),
            ClientMessage::Input {
                move_x,
                move_z,
                jump,
            } => self.handle_input(from, move_x, move_z, jump),
            ClientMessage::Leave => self.handle_leave(from),
        }
    }

    /// Advances simulation by `dt` seconds and queues interest-filtered updates.
    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        // Advance rate windows.
        for window in self.rates.values_mut() {
            window.elapsed += dt;
            if window.elapsed >= 1.0 {
                window.elapsed = 0.0;
                window.count = 0;
            }
        }

        let ids: Vec<PlayerId> = self.players.iter().map(|p| p.id()).collect();
        for player_id in ids {
            let Some(player) = self.players.get(player_id) else {
                continue;
            };
            let Some(entity) = player.character() else {
                continue;
            };
            let input = self.inputs.get(&player_id).copied().unwrap_or_default();
            let Some(prev) = self.world.transform(entity).copied() else {
                continue;
            };

            let mut dir_x = if input.move_x.is_finite() {
                input.move_x.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let mut dir_z = if input.move_z.is_finite() {
                input.move_z.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let len = (dir_x * dir_x + dir_z * dir_z).sqrt();
            if len > 1.0 {
                dir_x /= len;
                dir_z /= len;
            }

            let mut next = prev;
            next.position[0] += dir_x * self.move_speed * dt;
            next.position[2] += dir_z * self.move_speed * dt;
            // Simple jump: bump Y once when requested (placeholder, no physics yet).
            if input.jump && next.position[1] <= 0.01 {
                next.position[1] = 3.0;
            } else if next.position[1] > 0.0 {
                next.position[1] = (next.position[1] - 12.0 * dt).max(0.0);
            }

            if next.position != prev.position && next.is_finite() {
                self.world.set_transform(entity, next);
                self.push_transform_interested(entity, next, player_id);
            }

            // Consume one-shot jump.
            if let Some(stored) = self.inputs.get_mut(&player_id) {
                stored.jump = false;
            }
        }
    }

    /// Drains queued server messages. `None` target means broadcast.
    pub fn drain_outbound(&mut self) -> Vec<(Option<PlayerId>, ServerMessage)> {
        std::mem::take(&mut self.outbound)
    }

    fn push(&mut self, target: Option<PlayerId>, message: ServerMessage) {
        self.outbound.push((target, message));
    }

    fn push_transform_interested(
        &mut self,
        entity: Entity,
        transform: Transform,
        owner: PlayerId,
    ) {
        let origin = transform.position;
        let radius_sq = self.interest_radius * self.interest_radius;
        let msg = ServerMessage::TransformUpdated { entity, transform };

        // Always send to the owner.
        self.push(Some(owner), msg.clone());

        let observers: Vec<(PlayerId, [f32; 3])> = self
            .players
            .iter()
            .filter_map(|p| {
                let id = p.id();
                if id == owner {
                    return None;
                }
                let entity = p.character()?;
                let pos = self.world.transform(entity)?.position;
                Some((id, pos))
            })
            .collect();

        for (observer, pos) in observers {
            let dx = pos[0] - origin[0];
            let dy = pos[1] - origin[1];
            let dz = pos[2] - origin[2];
            if dx * dx + dy * dy + dz * dz <= radius_sq {
                self.push(Some(observer), msg.clone());
            }
        }
    }

    fn handle_join(&mut self, from: PlayerId, player_id: PlayerId, username: String) {
        if from != player_id {
            self.push(
                Some(from),
                ServerMessage::JoinRejected {
                    reason: JoinRejectReason::InvalidPlayerId,
                },
            );
            return;
        }

        let player = match Player::new(player_id, username) {
            Ok(player) => player,
            Err(err) => {
                self.push(
                    Some(from),
                    ServerMessage::JoinRejected { reason: err.into() },
                );
                return;
            }
        };

        if let Err(err) = self.players.insert(player) {
            self.push(
                Some(from),
                ServerMessage::JoinRejected { reason: err.into() },
            );
            return;
        }

        self.inputs.insert(player_id, PlayerInput::default());
        self.rates.insert(player_id, RateWindow::default());
        self.push(Some(from), ServerMessage::JoinAccepted { player_id });
    }

    fn handle_request_character(&mut self, from: PlayerId) {
        match self.players.spawn_character(&mut self.world, from) {
            Ok(entity) => {
                let transform = self.world.transform(entity).copied().unwrap_or_default();
                // Spawns are session-wide so late joiners still need a snapshot later.
                self.push(
                    None,
                    ServerMessage::CharacterSpawned {
                        player_id: from,
                        entity,
                        transform,
                    },
                );
            }
            Err(_) => {}
        }
    }

    fn handle_input(&mut self, from: PlayerId, move_x: f32, move_z: f32, jump: bool) {
        if self.players.get(from).is_none() {
            return;
        }
        if !move_x.is_finite() || !move_z.is_finite() {
            return;
        }

        let window = self.rates.entry(from).or_default();
        if window.count >= MAX_INPUTS_PER_SEC {
            return;
        }
        window.count += 1;

        self.inputs.insert(
            from,
            PlayerInput {
                move_x,
                move_z,
                jump,
            },
        );
    }

    fn handle_leave(&mut self, from: PlayerId) {
        if let Some(player) = self.players.get(from) {
            if let Some(entity) = player.character() {
                self.players.despawn_character(&mut self.world, from);
                self.push(
                    None,
                    ServerMessage::CharacterDespawned {
                        player_id: from,
                        entity,
                    },
                );
            }
        }

        self.inputs.remove(&from);
        self.rates.remove(&from);

        if self.players.remove(from).is_some() {
            self.push(None, ServerMessage::PlayerLeft { player_id: from });
        }
    }
}

/// Minimal client-side view used by tests and smoke clients.
#[derive(Debug, Default)]
pub struct ClientView {
    pub local_player: Option<PlayerId>,
    pub parts: HashMap<Entity, (String, Transform)>,
}

impl ClientView {
    pub fn apply(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::JoinAccepted { player_id } => {
                self.local_player = Some(*player_id);
            }
            ServerMessage::JoinRejected { .. } => {}
            ServerMessage::CharacterSpawned {
                entity, transform, ..
            } => {
                self.parts
                    .insert(*entity, ("character".to_string(), *transform));
            }
            ServerMessage::CharacterDespawned { entity, .. } => {
                self.parts.remove(entity);
            }
            ServerMessage::TransformUpdated { entity, transform } => {
                if let Some(entry) = self.parts.get_mut(entity) {
                    entry.1 = *transform;
                }
            }
            ServerMessage::PlayerLeft { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> PlayerId {
        PlayerId::new(value).unwrap()
    }

    #[test]
    fn join_spawn_input_tick_leave() {
        let mut session = Session::new();
        let player = id(42);

        session.handle(
            player,
            ClientMessage::Join {
                player_id: player,
                username: "Builder_42".into(),
            },
        );
        session.handle(player, ClientMessage::RequestCharacter);
        let entity = session.players().get(player).unwrap().character().unwrap();

        session.handle(
            player,
            ClientMessage::Input {
                move_x: 1.0,
                move_z: 0.0,
                jump: false,
            },
        );
        session.tick(0.05);

        let pos = session.world().transform(entity).unwrap().position;
        assert!(pos[0] > 0.0, "server should move character from input");

        session.handle(player, ClientMessage::Leave);
        assert!(session.players().is_empty());
        assert_eq!(session.world().part_count(), 0);
    }

    #[test]
    fn input_rate_limit_drops_excess() {
        let mut session = Session::new();
        let player = id(1);
        session.handle(
            player,
            ClientMessage::Join {
                player_id: player,
                username: "Racy".into(),
            },
        );
        session.handle(player, ClientMessage::RequestCharacter);

        for _ in 0..(MAX_INPUTS_PER_SEC + 10) {
            session.handle(
                player,
                ClientMessage::Input {
                    move_x: 1.0,
                    move_z: 0.0,
                    jump: false,
                },
            );
        }
        let window = session.rates.get(&player).unwrap();
        assert_eq!(window.count, MAX_INPUTS_PER_SEC);
    }

    #[test]
    fn interest_skips_far_observers() {
        let mut session = Session::new();
        let a = id(1);
        let b = id(2);
        session.handle(
            a,
            ClientMessage::Join {
                player_id: a,
                username: "Near".into(),
            },
        );
        session.handle(
            b,
            ClientMessage::Join {
                player_id: b,
                username: "Far_".into(),
            },
        );
        session.handle(a, ClientMessage::RequestCharacter);
        session.handle(b, ClientMessage::RequestCharacter);
        let _ = session.drain_outbound();

        // Place B far away.
        let entity_b = session.players().get(b).unwrap().character().unwrap();
        let far = Transform::new([10_000.0, 0.0, 0.0], [0.0; 3], [1.0; 3]);
        session.world.set_transform(entity_b, far);

        session.handle(
            a,
            ClientMessage::Input {
                move_x: 1.0,
                move_z: 0.0,
                jump: false,
            },
        );
        session.tick(0.05);
        let outbound = session.drain_outbound();
        let to_b = outbound
            .iter()
            .any(|(t, m)| *t == Some(b) && matches!(m, ServerMessage::TransformUpdated { .. }));
        assert!(!to_b, "far observer must not get transform stream");
        let to_a = outbound
            .iter()
            .any(|(t, m)| *t == Some(a) && matches!(m, ServerMessage::TransformUpdated { .. }));
        assert!(to_a, "owner must get own transform");
    }

    #[test]
    fn duplicate_join_is_rejected() {
        let mut session = Session::new();
        let player = id(7);
        session.handle(
            player,
            ClientMessage::Join {
                player_id: player,
                username: "FirstUser".into(),
            },
        );
        session.handle(
            player,
            ClientMessage::Join {
                player_id: player,
                username: "SecondUser".into(),
            },
        );
        let rejects: Vec<_> = session
            .drain_outbound()
            .into_iter()
            .filter_map(|(_, msg)| match msg {
                ServerMessage::JoinRejected { reason } => Some(reason),
                _ => None,
            })
            .collect();
        assert!(rejects.contains(&JoinRejectReason::DuplicatePlayer));
    }
}
