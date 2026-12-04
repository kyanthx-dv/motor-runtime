// O SDL2 ligado estaticamente no Windows usa o registro (advapi32), que a crate sdl2-sys não lista.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=advapi32");
    }
}
