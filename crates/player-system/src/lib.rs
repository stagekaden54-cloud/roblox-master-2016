//! Player identity and lifecycle primitives for Studworks.
//!
//! This crate deliberately models a player separately from their in-world
//! character. A player may be connected without a character, respawn into a
//! new character entity, or disconnect while the world cleans up that entity.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use studworks_engine_core::{Entity, Part, Transform, World, WorldError};

/// Stable account identifier assigned by the Studworks account service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlayerId(u64);

impl PlayerId {
    /// Creates an identifier. Zero is reserved as an invalid/unassigned value.
    pub const fn new(value: u64) -> Option<Self> {
        if value == 0 {
            None
        } else {
            Some(Self(value))
        }
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Stable identifier for a team within a game session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TeamId(u64);

impl TeamId {
    pub const fn new(value: u64) -> Option<Self> {
        if value == 0 {
            None
        } else {
            Some(Self(value))
        }
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Current connection lifecycle state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerStatus {
    Connected,
    Disconnecting,
}

/// Validation failures for player creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerError {
    InvalidId,
    InvalidUsername,
    DuplicatePlayer,
}

/// Failures while attaching a character to a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterError {
    UnknownPlayer,
    PlayerDisconnecting,
    World(WorldError),
}

/// A connected account in a game session.
///
/// The character is an optional world entity, not the player itself. This
/// separation allows players to join before spawning and to respawn without
/// changing their account identity.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    id: PlayerId,
    username: String,
    character: Option<Entity>,
    team: Option<TeamId>,
    respawn_transform: Option<Transform>,
    status: PlayerStatus,
}

impl Player {
    pub fn new(id: PlayerId, username: impl Into<String>) -> Result<Self, PlayerError> {
        let username = username.into();
        if !valid_username(&username) {
            return Err(PlayerError::InvalidUsername);
        }

        Ok(Self {
            id,
            username,
            character: None,
            team: None,
            respawn_transform: None,
            status: PlayerStatus::Connected,
        })
    }

    pub const fn id(&self) -> PlayerId {
        self.id
    }

    pub fn username(&self) -> &str {
        &self.username
    }

    pub const fn character(&self) -> Option<Entity> {
        self.character
    }

    pub const fn team(&self) -> Option<TeamId> {
        self.team
    }

    pub const fn status(&self) -> PlayerStatus {
        self.status
    }

    pub fn respawn_transform(&self) -> Option<&Transform> {
        self.respawn_transform.as_ref()
    }

    pub fn set_character(&mut self, character: Option<Entity>) {
        self.character = character;
    }

    pub fn set_team(&mut self, team: Option<TeamId>) {
        self.team = team;
    }

    pub fn set_respawn_transform(&mut self, transform: Option<Transform>) {
        self.respawn_transform = transform;
    }

    pub fn begin_disconnect(&mut self) {
        self.status = PlayerStatus::Disconnecting;
        self.character = None;
    }
}

/// Session-scoped registry of players.
///
/// Network transport code will own sockets and authentication. This directory
/// only tracks validated player records and their session lifecycle.
#[derive(Debug, Default)]
pub struct PlayerDirectory {
    players: HashMap<PlayerId, Player>,
}

impl PlayerDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, player: Player) -> Result<(), PlayerError> {
        if self.players.contains_key(&player.id()) {
            return Err(PlayerError::DuplicatePlayer);
        }
        self.players.insert(player.id(), player);
        Ok(())
    }

    pub fn get(&self, id: PlayerId) -> Option<&Player> {
        self.players.get(&id)
    }

    pub fn get_mut(&mut self, id: PlayerId) -> Option<&mut Player> {
        self.players.get_mut(&id)
    }

    pub fn remove(&mut self, id: PlayerId) -> Option<Player> {
        self.players.remove(&id)
    }

    pub fn len(&self) -> usize {
        self.players.len()
    }

    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
    }

    /// Spawns a simple character root part for the player and attaches it.
    ///
    /// If the player already has a character, the previous entity is despawned
    /// from the world first. Uses `respawn_transform` when set, otherwise the
    /// default transform.
    pub fn spawn_character(
        &mut self,
        world: &mut World,
        player_id: PlayerId,
    ) -> Result<Entity, CharacterError> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(CharacterError::UnknownPlayer)?;

        if player.status == PlayerStatus::Disconnecting {
            return Err(CharacterError::PlayerDisconnecting);
        }

        if let Some(previous) = player.character.take() {
            world.despawn(previous);
        }

        let transform = player.respawn_transform.unwrap_or_default();
        let name = format!("{}_Character", player.username);
        let entity = world
            .spawn_part(Part::new(name, false), transform)
            .map_err(CharacterError::World)?;

        player.character = Some(entity);
        Ok(entity)
    }

    /// Detaches and despawns the player's character entity, if any.
    pub fn despawn_character(&mut self, world: &mut World, player_id: PlayerId) -> bool {
        let Some(player) = self.players.get_mut(&player_id) else {
            return false;
        };

        let Some(entity) = player.character.take() else {
            return false;
        };

        world.despawn(entity)
    }
}

fn valid_username(value: &str) -> bool {
    (3..=20).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(id: u64, name: &str) -> Player {
        Player::new(PlayerId::new(id).unwrap(), name).unwrap()
    }

    #[test]
    fn player_exists_independently_of_character() {
        let player = player(42, "Builder_42");
        assert_eq!(player.character(), None);
        assert_eq!(player.status(), PlayerStatus::Connected);
    }

    #[test]
    fn character_reference_can_be_attached_and_cleared() {
        let mut world = World::new();
        let character = world
            .spawn_part(Part::new("CharacterRoot", false), Transform::default())
            .unwrap();
        let mut player = player(42, "Builder_42");

        player.set_character(Some(character));
        assert_eq!(player.character(), Some(character));

        player.begin_disconnect();
        assert_eq!(player.character(), None);
        assert_eq!(player.status(), PlayerStatus::Disconnecting);
    }

    #[test]
    fn directory_rejects_duplicate_ids() {
        let mut directory = PlayerDirectory::new();
        directory.insert(player(42, "Builder_42")).unwrap();
        assert_eq!(
            directory.insert(player(42, "AnotherUser")),
            Err(PlayerError::DuplicatePlayer)
        );
        assert_eq!(directory.len(), 1);
    }

    #[test]
    fn username_validation_is_explicit() {
        assert_eq!(
            Player::new(PlayerId::new(1).unwrap(), "ab"),
            Err(PlayerError::InvalidUsername)
        );
        assert_eq!(
            Player::new(PlayerId::new(1).unwrap(), "valid_name"),
            Ok(player(1, "valid_name"))
        );
    }

    #[test]
    fn directory_removes_player_by_stable_id() {
        let mut directory = PlayerDirectory::new();
        directory.insert(player(7, "PlayerSeven")).unwrap();
        assert_eq!(
            directory
                .remove(PlayerId::new(7).unwrap())
                .unwrap()
                .username(),
            "PlayerSeven"
        );
        assert!(directory.is_empty());
    }

    #[test]
    fn spawn_character_attaches_world_entity() {
        let mut directory = PlayerDirectory::new();
        let mut world = World::new();
        let id = PlayerId::new(9).unwrap();
        directory.insert(player(9, "Spawner")).unwrap();

        let entity = directory.spawn_character(&mut world, id).unwrap();

        assert_eq!(directory.get(id).unwrap().character(), Some(entity));
        assert_eq!(world.part_count(), 1);
        assert_eq!(
            world.part(entity).map(Part::name),
            Some("Spawner_Character")
        );
    }

    #[test]
    fn spawn_character_replaces_previous_entity() {
        let mut directory = PlayerDirectory::new();
        let mut world = World::new();
        let id = PlayerId::new(9).unwrap();
        directory.insert(player(9, "Spawner")).unwrap();

        let first = directory.spawn_character(&mut world, id).unwrap();
        let second = directory.spawn_character(&mut world, id).unwrap();

        assert_ne!(first, second);
        assert!(!world.contains(first));
        assert!(world.contains(second));
        assert_eq!(world.part_count(), 1);
    }

    #[test]
    fn despawn_character_clears_attachment() {
        let mut directory = PlayerDirectory::new();
        let mut world = World::new();
        let id = PlayerId::new(3).unwrap();
        directory.insert(player(3, "Leaver")).unwrap();

        let entity = directory.spawn_character(&mut world, id).unwrap();
        assert!(directory.despawn_character(&mut world, id));
        assert_eq!(directory.get(id).unwrap().character(), None);
        assert!(!world.contains(entity));
    }
}
