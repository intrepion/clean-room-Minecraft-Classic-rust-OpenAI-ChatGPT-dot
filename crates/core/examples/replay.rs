//! One fixed workload for cross-host parity; --bytes writes only the save on stdout.
use island_core::{Edit, Game};
use std::io::{self, Write};
use std::time::Instant;

fn main() -> io::Result<()> {
    let start = Instant::now();
    let mut world = Game::new(87);
    let generation = start.elapsed();
    let start = Instant::now();
    for i in 0..600 {
        world.tick(i % 3 - 1, i % 5 - 2, i % 23 == 0);
        if i % 9 == 0 {
            world.look(i % 40 - 20, 1);
        }
        if i % 13 == 0 {
            world.edit(Edit::Break);
        }
    }
    let simulation = start.elapsed();
    let start = Instant::now();
    let mut mesh = Vec::new();
    world.mesh(&mut mesh);
    let meshing = start.elapsed();
    let bytes = world.save();
    if std::env::args().any(|a| a == "--bytes") {
        io::stdout().lock().write_all(&bytes)
    } else {
        println!(
            "{{\"ticks\":600,\"generation_ns\":{},\"simulation_ns\":{},\"meshing_ns\":{},\"triangles\":{},\"save_bytes\":{}}}",
            generation.as_nanos(),
            simulation.as_nanos(),
            meshing.as_nanos(),
            mesh.len() / 18,
            bytes.len()
        );
        Ok(())
    }
}
