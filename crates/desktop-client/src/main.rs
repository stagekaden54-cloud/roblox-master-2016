//! Headless desktop loopback client for Studworks.
//!
//! Drives the authoritative in-process Session, applies ServerMessages to a
//! ClientView, and prints a simple text "render" of known parts.
//!
//! A full wgpu cube renderer is the natural next step once the CI toolchain
//! can pull modern wgpu/winit without friction.

use studworks_engine_core::Transform;
use studworks_net_proto::{ClientMessage, ClientView, Session};
use studworks_player_system::PlayerId;

fn ascii_render(view: &ClientView) {
    println!("--- frame ---");
    println!("local_player={:?}", view.local_player);
    let mut rows: Vec<(i32, i32, String)> = view
        .parts
        .iter()
        .map(|(entity, (label, transform))| {
            let x = transform.position[0].round() as i32;
            let z = transform.position[2].round() as i32;
            (
                x,
                z,
                format!(
                    "E{} '{}' pos=[{:.1}, {:.1}, {:.1}]",
                    entity.index(),
                    label,
                    transform.position[0],
                    transform.position[1],
                    transform.position[2]
                ),
            )
        })
        .collect();
    rows.sort_by_key(|(x, z, _)| (*z, *x));
    if rows.is_empty() {
        println!("  (no parts)");
    } else {
        for (_, _, line) in rows {
            println!("  {line}");
        }
    }
    println!();
}

fn apply_outbound(session: &mut Session, view: &mut ClientView, for_player: PlayerId) {
    for (target, message) in session.drain_outbound() {
        // Apply directed messages for this player, and all broadcasts.
        if target.is_none() || target == Some(for_player) {
            view.apply(&message);
        }
    }
}

fn main() {
    println!("Studworks headless loopback client");
    let mut session = Session::new();
    let mut view = ClientView::default();

    let local = PlayerId::new(1).expect("valid id");
    let peer = PlayerId::new(2).expect("valid id");

    // Local joins + spawns character
    session.handle(
        local,
        ClientMessage::Join {
            player_id: local,
            username: "Local".into(),
        },
    );
    session.handle(local, ClientMessage::RequestCharacter);
    apply_outbound(&mut session, &mut view, local);
    println!("After Local join + RequestCharacter:");
    ascii_render(&view);

    // Peer joins + spawns (Local sees broadcast CharacterSpawned)
    session.handle(
        peer,
        ClientMessage::Join {
            player_id: peer,
            username: "Peer".into(),
        },
    );
    session.handle(peer, ClientMessage::RequestCharacter);
    apply_outbound(&mut session, &mut view, local);
    println!("After Peer join + RequestCharacter (Local view):");
    ascii_render(&view);

    // Move local character a few steps
    for step in 0..5 {
        let transform = Transform::new([step as f32 * 2.0, 0.0, 0.0], [0.0; 3], [1.0; 3]);
        session.handle(
            local,
            ClientMessage::SetCharacterTransform { transform },
        );
        apply_outbound(&mut session, &mut view, local);
        println!("After move step {step}:");
        ascii_render(&view);
    }

    // Peer leaves
    session.handle(peer, ClientMessage::Leave);
    apply_outbound(&mut session, &mut view, local);
    println!("After Peer leave:");
    ascii_render(&view);

    // Local leaves
    session.handle(local, ClientMessage::Leave);
    apply_outbound(&mut session, &mut view, local);
    println!("After Local leave:");
    ascii_render(&view);

    println!("Done. Core loopback path is healthy.");
}
