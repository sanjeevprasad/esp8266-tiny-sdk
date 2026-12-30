fn main() {
    for arg in [
        "-Teagle.app.v6.ld",
        "-nostartfiles",
        "-Wl,--gc-sections",
        "-Wl,--no-check-sections",
        "-Wl,-static",
        "-Wl,-u,call_user_start",
        // See src/bigflash.rs.
        "-Wl,--wrap=Cache_Read_Enable",
    ] {
        println!("cargo::rustc-link-arg-bins={arg}");
    }
    println!("cargo::rerun-if-changed=esp8266-sys/vendor/ld");
}
