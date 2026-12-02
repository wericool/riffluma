fn main() {
    println!("cargo:rerun-if-changed=resources/riffluma.rc");
    println!("cargo:rerun-if-changed=resources/riffluma.ico");
    embed_resource::compile("resources/riffluma.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows resource compiler");
}
