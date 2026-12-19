fn main() {
    println!("cargo:rerun-if-changed=proto/saves.pb");
    connectrpc_build::Config::new()
        .descriptor_set("proto/saves.pb")
        .files(&["saves.proto"])
        .generate_json(false)
        .include_file("_connectrpc.rs")
        .compile()
        .expect("generate save protocol bindings");
}
