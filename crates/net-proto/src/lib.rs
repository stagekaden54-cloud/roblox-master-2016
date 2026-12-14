//! Clean-room session protocol for Studworks.
//!
//! This is intentionally not wire-compatible with the 2016 RakNet protocol.
//! It captures the same *roles* (join, spawn, transform sync, leave) so a
//! real transport can be layered on later.

mod codec;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use studworks_engine_core::{Entity, Transform, World};
use studworks_player_system::{Player, PlayerDirectory, PlayerError, PlayerId};

pub use codec::{encode, try_decode, CodecError, WireEnvelope};

/// Messages sent from a client toward the authoritative session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Join {
        player_id: PlayerId,
        username: String,
    },
    RequestCharacter,
    SetCharacterTransform {
        transform: Transform,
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

/// In-process authoritative session used for tests and early tooling.
///
/// A future network front-end can drive this type from socket reads without
/// changing the world/player rules.
#[derive(Debug, Default)]
pub struct Session {
    world: World,
    players: PlayerDirectory,
    outbound: Vec<(Option<PlayerId>, ServerMessage)>,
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
            ClientMessage::SetCharacterTransform { transform } => {
                self.handle_set_transform(from, transform)
            }
            ClientMessage::Leave => self.handle_leave(from),
        }
    }

    /// Drains queued server messages. `None` target means broadcast.
    pub fn drain_outbound(&mut self) -> Vec<(Option<PlayerId>, ServerMessage)> {
        std::mem::take(&mut self.outbound)
    }

    fn push(&mut self, target: Option<PlayerId>, message: ServerMessage) {
        self.outbound.push((target, message));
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

        self.push(Some(from), ServerMessage::JoinAccepted { player_id });
    }

    fn handle_request_character(&mut self, from: PlayerId) {
        match self.players.spawn_character(&mut self.world, from) {
            Ok(entity) => {
                let transform = self.world.transform(entity).copied().unwrap_or_default();
                self.push(
                    None,
                    ServerMessage::CharacterSpawned {
                        player_id: from,
                        entity,
                        transform,
                    },
                );
            }
            Err(_) => {
                // Unknown or disconnecting player: ignore for now.
            }
        }
    }

    fn handle_set_transform(&mut self, from: PlayerId, transform: Transform) {
        if !transform.is_finite() {
            return;
        }

        let Some(player) = self.players.get(from) else {
            return;
        };
        let Some(entity) = player.character() else {
            return;
        };

        if self.world.set_transform(entity, transform) {
            self.push(None, ServerMessage::TransformUpdated { entity, transform });
        }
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

        if self.players.remove(from).is_some() {
            self.push(None, ServerMessage::PlayerLeft { player_id: from });
        }
    }
}

/// Minimal client-side view used by the loopback test harness.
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
    use studworks_engine_core::Part;

    fn id(value: u64) -> PlayerId {
        PlayerId::new(value).unwrap()
    }

    #[test]
    fn join_spawn_move_leave_loopback() {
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

        let mut view = ClientView::default();
        let outbound = session.drain_outbound();
        for (_, message) in &outbound {
            view.apply(message);
        }

        assert!(outbound.iter().any(|(_, msg)| matches!(
            msg,
            ServerMessage::JoinAccepted { player_id } if *player_id == player
        )));
        let entity = outbound.iter().find_map(|(_, msg)| match msg {
            ServerMessage::CharacterSpawned { entity, .. } => Some(*entity),
            _ => None,
        });
        let entity = entity.expect("character should spawn");
        assert!(session.world().contains(entity));
        assert!(view.parts.contains_key(&entity));

        let moved = Transform::new([3.0, 0.0, 1.0], [0.0; 3], [1.0; 3]);
        session.handle(
            player,
            ClientMessage::SetCharacterTransform { transform: moved },
        );
        assert_eq!(session.world().transform(entity), Some(&moved));

        for (_, message) in session.drain_outbound() {
            view.apply(&message);
        }
        assert_eq!(view.parts.get(&entity).map(|(_, t)| *t), Some(moved));

        session.handle(player, ClientMessage::Leave);
        assert!(session.players().is_empty());
        assert_eq!(session.world().part_count(), 0);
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
        assert_eq!(session.players().len(), 1);
    }

    #[test]
    fn non_finite_transform_is_ignored() {
        let mut session = Session::new();
        let player = id(1);
        session.handle(
            player,
            ClientMessage::Join {
                player_id: player,
                username: "Finite".into(),
            },
        );
        session.handle(player, ClientMessage::RequestCharacter);
        let entity = session.players().get(player).unwrap().character().unwrap();

        session.handle(
            player,
            ClientMessage::SetCharacterTransform {
                transform: Transform::new([f32::NAN, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            },
        );

        assert_eq!(
            session.world().transform(entity),
            Some(&Transform::default())
        );
        assert!(session.world().part(entity).map(Part::name).is_some());
    }
}
