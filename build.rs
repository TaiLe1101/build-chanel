fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/icons/build_channel.ico");
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icons/build_channel.ico");
        res.set("ProductName", "Auto YouTube Studio");
        res.set("FileDescription", "Auto YouTube Studio");
        if let Err(err) = res.compile() {
            panic!("Failed to compile Windows icon resource: {err}");
        }
    }
}
