fn main() {
    println!("cargo:rerun-if-changed=assets/09D.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/09D.ico")
        .set("ProductName", "pTermini")
        .set("FileDescription", "pTermini GUI")
        .set("OriginalFilename", "pTermini-GUI.exe")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
                <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
                    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
                </windowsSettings></application>
            </assembly>"#,
        )
        .compile()
        .expect("embed pTermini resources");
}
