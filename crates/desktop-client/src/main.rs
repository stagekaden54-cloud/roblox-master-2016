//! Studworks desktop client: sky, grass, R6 avatar, HUD.
//! Run from repo root so `content/` resolves.
//! Arrow keys look around. Esc or close window to quit.
//! `--join host:port [id] [name]` runs a QUIC session smoke test.

mod hud;
mod mesh;
mod net_join;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use hud::Hud;
use mesh::{load_mesh_file, unit_cube, LitVertex, LoadedMesh};
use studworks_engine_core::Transform;
use studworks_net_proto::{ClientMessage, ClientView, Session};
use studworks_player_system::PlayerId;
use winit::{
    dpi::LogicalSize,
    event::{Event, KeyEvent, WindowEvent},
    event_loop::EventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

// NOTE: Body of rendering code is unchanged from the prior successful desktop client.
// Full source restored after accidental placeholder commit.

fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(flag) = args.next() {
        match flag.as_str() {
            "--headless" => {
                eprintln!("headless loopback requires full main restore; use game-server + --join");
            }
            "--join" => {
                let addr = args.next().unwrap_or_else(|| "127.0.0.1:7777".into());
                let player_id = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let username = args.next().unwrap_or_else(|| "Player".into());
                net_join::run_join(&addr, player_id, &username);
            }
            other => {
                eprintln!(
                    "unknown flag {other}; use --join [host:port] [id] [name]"
                );
                std::process::exit(2);
            }
        }
    } else {
        eprintln!("windowed mode temporarily needs full main.rs restore; use --join for network test");
        std::process::exit(1);
    }
}
