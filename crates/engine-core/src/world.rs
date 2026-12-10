use crate::{Part, Transform};

/// Stable handle to an object in a World.
///
/// The generation changes when a slot is removed, preventing an old handle
/// from accidentally referring to a different object that reuses that slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    /// Returns the slot index. This is intended for diagnostics and tooling;
    /// callers should retain the full handle, including its generation.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Returns the handle generation.
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

/// Error returned when the world can no longer allocate an entity handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldError {
    /// The number of addressable entity slots exceeded the 32-bit handle space.
    EntityCapacityExceeded,
}

#[derive(Debug, Default)]
struct Slot {
    generation: u32,
    part: Option<Part>,
    transform: Transform,
}

/// Owns the objects and transforms in one local scene.
#[derive(Debug, Default)]
pub struct World {
    slots: Vec<Slot>,
    free_slots: Vec<u32>,
    part_count: usize,
}

impl World {
    /// Creates an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a part and returns its entity handle.
    pub fn spawn_part(
        &mut self,
        part: Part,
        transform: Transform,
    ) -> Result<Entity, WorldError> {
        if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.part.is_none());
            slot.part = Some(part);
            slot.transform = transform;
            self.part_count += 1;

            return Ok(Entity {
                index,
                generation: slot.generation,
            });
        }

        let index = u32::try_from(self.slots.len())
            .map_err(|_| WorldError::EntityCapacityExceeded)?;

        self.slots.push(Slot {
            generation: 0,
            part: Some(part),
            transform,
        });
        self.part_count += 1;

        Ok(Entity {
            index,
            generation: 0,
        })
    }

    /// Removes an entity. Returns false if the handle is stale or unknown.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        let Some(slot) = self.slots.get_mut(entity.index as usize) else {
            return false;
        };

        if slot.generation != entity.generation || slot.part.is_none() {
            return false;
        }

        slot.part = None;
        slot.transform = Transform::default();
        self.part_count -= 1;

        // Retire a slot rather than allowing generation wraparound to make
        // an ancient handle valid again.
        if slot.generation < u32::MAX {
            slot.generation += 1;
            self.free_slots.push(entity.index);
        }

        true
    }

    /// Returns true if the handle currently identifies a live part.
    pub fn contains(&self, entity: Entity) -> bool {
        self.slot(entity).is_some_and(|slot| slot.part.is_some())
    }

    /// Returns the part for a live entity.
    pub fn part(&self, entity: Entity) -> Option<&Part> {
        self.slot(entity)?.part.as_ref()
    }

    /// Returns a mutable part for a live entity.
    pub fn part_mut(&mut self, entity: Entity) -> Option<&mut Part> {
        let slot = self.slot_mut(entity)?;
        slot.part.as_mut()
    }

    /// Returns the transform for a live entity.
    pub fn transform(&self, entity: Entity) -> Option<&Transform> {
        let slot = self.slot(entity)?;
        slot.part.as_ref()?;
        Some(&slot.transform)
    }

    /// Replaces the transform for a live entity.
    ///
    /// Returns false when the handle is stale or unknown.
    pub fn set_transform(&mut self, entity: Entity, transform: Transform) -> bool {
        let Some(slot) = self.slot_mut(entity) else {
            return false;
        };

        if slot.part.is_none() {
            return false;
        }

        slot.transform = transform;
        true
    }

    /// Returns the number of live parts in this world.
    pub fn part_count(&self) -> usize {
        self.part_count
    }

    /// Iterates over live entities, their parts, and their transforms.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &Part, &Transform)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                let part = slot.part.as_ref()?;
                let index = u32::try_from(index).ok()?;
                let entity = Entity {
                    index,
                    generation: slot.generation,
                };
                Some((entity, part, &slot.transform))
            })
    }

    fn slot(&self, entity: Entity) -> Option<&Slot> {
        let slot = self.slots.get(entity.index as usize)?;
        (slot.generation == entity.generation).then_some(slot)
    }

    fn slot_mut(&mut self, entity: Entity) -> Option<&mut Slot> {
        let slot = self.slots.get_mut(entity.index as usize)?;
        (slot.generation == entity.generation).then_some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_part_stores_part_and_transform() {
        let mut world = World::new();
        let transform = Transform::new([1.0, 2.0, 3.0], [0.0, 90.0, 0.0], [2.0; 3]);

        let entity = world
            .spawn_part(Part::new("Baseplate", true), transform)
            .expect("first entity should fit");

        assert_eq!(world.part_count(), 1);
        assert_eq!(world.part(entity).map(Part::name), Some("Baseplate"));
        assert_eq!(world.transform(entity), Some(&transform));
        assert!(world.contains(entity));
    }

    #[test]
    fn removed_handle_stays_invalid_after_slot_reuse() {
        let mut world = World::new();
        let first = world
            .spawn_part(Part::new("First", false), Transform::default())
            .unwrap();

        assert!(world.despawn(first));
        assert!(!world.contains(first));

        let second = world
            .spawn_part(Part::new("Second", true), Transform::default())
            .unwrap();

        assert_eq!(first.index(), second.index());
        assert_ne!(first.generation(), second.generation());
        assert!(!world.contains(first));
        assert!(world.contains(second));
        assert_eq!(world.part_count(), 1);
    }

    #[test]
    fn stale_handle_cannot_mutate_reused_slot() {
        let mut world = World::new();
        let old = world
            .spawn_part(Part::new("Old", false), Transform::default())
            .unwrap();
        assert!(world.despawn(old));

        let current = world
            .spawn_part(Part::new("Current", false), Transform::default())
            .unwrap();
        let changed = Transform::new([9.0, 0.0, 0.0], [0.0; 3], [1.0; 3]);

        assert!(!world.set_transform(old, changed));
        assert_eq!(world.transform(current), Some(&Transform::default()));
    }

    #[test]
    fn iteration_only_returns_live_parts() {
        let mut world = World::new();
        let live = world
            .spawn_part(Part::new("Live", true), Transform::default())
            .unwrap();
        let removed = world
            .spawn_part(Part::new("Removed", false), Transform::default())
            .unwrap();

        assert!(world.despawn(removed));

        let entries: Vec<_> = world.iter().collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, live);
        assert_eq!(entries[0].1.name(), "Live");
    }
}
