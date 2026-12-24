fn main() {
    println!("cargo:rerun-if-changed=res/PerfBar.rc");
    println!("cargo:rerun-if-changed=res/app.ico");
    println!("cargo:rerun-if-changed=res/app.manifest");
    embed_resource::compile("res/PerfBar.rc", embed_resource::NONE).manifest_required().unwrap();
}
