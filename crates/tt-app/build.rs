//! Build script: nhắc Cargo build lại khi file này đổi.
//! (Subsystem WINDOWS đã do attribute `windows_subsystem` trong main.rs đảm nhiệm)

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
}
