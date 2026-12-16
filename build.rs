fn main() {
    // Embute o ícone do aplicativo no .exe (somente no Windows).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=não foi possível embutir o ícone: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
}
