//! (lab) Writes the performance panels' pictures, with figures of a run, into the folder given:
//! `cargo run -p larp-gpu --example panel_pictures --features panel-pictures -- <folder>`.

fn main() {
    let dir = std::env::args_os()
        .nth(1)
        .expect("the folder to write into");
    larp_gpu::overlay::write_pictures(std::path::Path::new(&dir));
}
