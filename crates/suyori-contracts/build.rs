const PROTO_FILES: &[&str] = &[
    "suyori/common/v1/types.proto",
    "suyori/plugin/v1/plugin.proto",
    "suyori/plugin/v1/identity.proto",
    "suyori/plugin/v1/library.proto",
    "suyori/plugin/v1/metadata.proto",
    "suyori/plugin/v1/mapping.proto",
    "suyori/plugin/v1/catalog.proto",
    "suyori/plugin/v1/indexer.proto",
    "suyori/plugin/v1/release_intel.proto",
    "suyori/plugin/v1/source.proto",
    "suyori/plugin/v1/playback.proto",
    "suyori/plugin/v1/social.proto",
    "suyori/api/v1/discovery.proto",
    "suyori/api/v1/public.proto",
    "suyori/ops/v1/ops.proto",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=descriptor.bin");

    connectrpc_build::Config::new()
        .descriptor_set("descriptor.bin")
        .files(PROTO_FILES)
        .generate_json(cfg!(feature = "json"))
        .emit_register_fn(true)
        .gate_client_feature(true)
        .client_feature_name("client")
        .include_file("_connectrpc.rs")
        .compile()?;

    Ok(())
}
