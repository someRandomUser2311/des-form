fn main() {
    // `include_dir!` embeds these folders; rebuild when their contents change.
    println!("cargo:rerun-if-changed=../../resources/design-systems");
    println!("cargo:rerun-if-changed=../../resources/templates");
}
