fn main() {
    println!("cargo:rerun-if-changed=limzshell-native.rc");
    println!("cargo:rerun-if-changed=limzshell-native.manifest");
    println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
    let _ = embed_resource::compile("limzshell-native.rc", embed_resource::NONE);
}
