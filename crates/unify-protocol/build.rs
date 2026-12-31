fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protoc_path = protoc_bin_vendored::protoc_bin_path()?;
    // Safe in build.rs before any threads are spawned.
    unsafe {
        std::env::set_var("PROTOC", protoc_path);
    }

    let proto_file = "../../protocol/schemas/unify_v1.proto";
    println!("cargo:rerun-if-changed={proto_file}");

    prost_build::Config::new()
        .type_attribute(".unify.v1.GalleryItem", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute(".unify.v1.GalleryPage", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute(".unify.v1.ContactEntry", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute(".unify.v1.ContactPage", "#[derive(serde::Serialize, serde::Deserialize)]")
        .compile_protos(&[proto_file], &["../../protocol/schemas"])?;
    Ok(())
}
