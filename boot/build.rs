use std::env;

fn main() {
    let Ok(root) = env::var("CARGO_MANIFEST_DIR") else {
        panic!("CARGO_MANIFEST_DIR is not set");
    };
    for arg in [
        format!("-L{root}"),
        format!("-L{root}/../esp8266-sys/vendor/ld"),
        "-Tboot.ld".to_owned(),
        "-nostartfiles".to_owned(),
        "-Wl,--gc-sections".to_owned(),
        "-Wl,-static".to_owned(),
        "-Wl,-u,call_user_start".to_owned(),
    ] {
        println!("cargo::rustc-link-arg-bins={arg}");
    }
    println!("cargo::rerun-if-changed=boot.ld");
}
