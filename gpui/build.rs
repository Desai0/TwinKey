#[path = "../assets/icon.rs"]
mod icon;
fn main() {
    println!("cargo:rerun-if-changed=../assets/icon.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        icon::generate(&out);
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "TwinKey GPUI")
            .set("FileDescription", "TwinKey · GPUI")
            .set_icon(out.join("twinkey.ico").to_str().unwrap());
        res.compile().unwrap();
    }
}
