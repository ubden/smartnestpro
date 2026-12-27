//! Windows'ta `snp.exe` dosyasına ürün adı ve sürüm yazar.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        // Sürüm alanları Cargo.toml'dan gelir.
        let mut file = tauri_winres::WindowsResource::new();
        file.set("ProductName", "SmartNestPro")
            .set("CompanyName", "Ubden")
            .set("FileDescription", "SmartNestPro command line")
            .set("LegalCopyright", "© 2026 Ubden®")
            .set("InternalName", "snp")
            .set("OriginalFilename", "snp.exe");
        file.compile().expect("sürüm bilgisi eklenemedi");
    }
}
