fn main() {
    println!("cargo:rerun-if-changed=assets");
    embed_resource::compile("assets/notify.rc", embed_resource::NONE)
        .manifest_required()
        .expect("embedding assets/notify.rc failed (needs windres or rc.exe)");
}
