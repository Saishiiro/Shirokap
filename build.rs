// Intègre assets/logo.ico comme icône et les informations de version (Propriétés > Détails) du fichier shirokap.exe (si l'outil Windows `rc` est dispo ; sinon on continue sans).
fn main() {
    println!("cargo:rerun-if-changed=assets/logo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").map(|o| o == "windows").unwrap_or(false) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo.ico")
            .set("ProductName", "Shirokap")
            // le nom montré par le gestionnaire des tâches et le mélangeur de volume
            .set("FileDescription", "Shirokap")
            .set("CompanyName", "Saishiiro")
            .set("LegalCopyright", "Copyright (c) 2026 Saishiiro")
            .set("OriginalFilename", "shirokap.exe")
            // contrôles Windows modernes (boutons, champs) pour les petites fenêtres Win32 de l'appli
            .set_manifest(
                r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#,
            );
        if let Err(e) = res.compile() {
            println!("cargo:warning=icone de l'exe ignoree : {e}");
        }
        // OBS (obs.dll) n'est chargé qu'au premier appel : l'exe démarre sans lui, et seule la copie
        // posée à côté du moteur vidéo téléchargé s'en sert (voir src/obsrt.rs)
        if std::env::var("CARGO_CFG_TARGET_ENV").map(|e| e == "msvc").unwrap_or(false) {
            println!("cargo:rustc-link-lib=dylib=delayimp");
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:obs.dll");
        }
    }
}
