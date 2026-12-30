use std::env;

fn main() {
    let Ok(root) = env::var("CARGO_MANIFEST_DIR") else {
        panic!("CARGO_MANIFEST_DIR is not set");
    };
    println!("cargo::rustc-link-search=native={root}/vendor/lib");
    println!("cargo::rustc-link-search=native={root}/vendor/ld");
    println!("cargo::metadata=vendor_dir={root}/vendor");
    println!("cargo::rerun-if-changed=vendor");
}
