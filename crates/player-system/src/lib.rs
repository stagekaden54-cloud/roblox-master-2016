//! Player identity and lifecycle primitives for Studworks.
 //!
 //! This crate deliberately models a player separately from their in-world
 //! character. A player may be connected without a character, respawn into a
 //! new character entity, or disconnect while the world cleans up that entity.

use std::collections::HashMap;

use studworks_engine_core::{Entity, Transform};

/// Stable account identifier assigned by the Studworks account service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(u64);

impl PlayerId {
    /// Creates an identifier. Zero is reserved as an invalid/unassigned value.
    pub const fn new(value: u64) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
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
        if value == 0 { None } else { Some(Self(value)) }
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

    pub const fn id(&self) -> PlayerId { self.id }
    pub fn username(&self) -> &str { &self.username }
    pub const fn character(&self) -> Option<Entity> { self.character }
    pub const fn team(&self) -> Option<TeamId> { self.team }
    pub const fn status(&self) -> PlayerStatus { self.status }
    pub fn respawn_transform(&self) -> Option<&Transform> { self.respawn_transform.as_ref() }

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
    pub fn new() -> Self { Self::default() }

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

    pub fn len(&self) -> usize { self.players.len() }
    pub fn is_empty(&self) -> bool { self.players.is_empty() }

    pub fn iter(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
    }
}

fn valid_username(value: &str) -> bool {
    (3..=20).contains(&value.len())
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use studworks_engine_core::{Part, World};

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
        let character = world.spawn_part(Part::new("CharacterRoot", false), Transform::default()).unwrap();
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
        assert_eq!(directory.insert(player(42, "AnotherUser")), Err(PlayerError::DuplicatePlayer));
        assert_eq!(directory.len(), 1);
    }

    #[test]
    fn username_validation_is_explicit() {
        assert_eq!(Player::new(PlayerId::new(1).unwrap(), "ab"), Err(PlayerError::InvalidUsername));
        assert_eq!(Player::new(PlayerId::new(1).unwrap(), "valid_name"), Ok(player(1, "valid_name")));
    }

    #[test]
    fn directory_removes_player_by_stable_id() {
        let mut directory = PlayerDirectory::new();
        directory.insert(player(7, "PlayerSeven")).unwrap();
        assert_eq!(directory.remove(PlayerId::new(7).unwrap()).unwrap().username(), "PlayerSeven");
        assert!(directory.is_empty());
    }
}
