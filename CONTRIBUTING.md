# Katkı / Contributing

Hata bildirimi, gerçek dosya örneği, post ve çeviri katkıları çok işe yarar. / Bug reports, real sample files, posts and translations are very welcome.

## Hata bildirirken / Reporting a problem

Sürümü (Ayarlar → Hakkında), sistemi ve adımları yaz. Mümkünse sorunu gösteren `.snest` veya DXF dosyasını ekle. **Müşteri çizimi veya kişisel bilgi yükleme.** / Give the version (Settings → About), your system and the steps. Attach a `.snest` or DXF that shows the problem if you can. **Do not upload customer drawings or personal data.**

## Derleme / Building

Gerekenler / Requirements: Rust (sürümü `rust-toolchain.toml` belirler), Node.js 24, Windows'ta Visual Studio Build Tools, Linux'ta `libwebkit2gtk-4.1-dev` ve `librsvg2-dev`, macOS'ta Xcode Command Line Tools.

```
npm --prefix ui ci
node tools/paket/motor.mjs dunnock    # macOS ve Linux; Windows dosyası depoda hazır
npm --prefix ui run app               # uygulamayı açar
npm --prefix ui run app:build         # kurulum paketi
```

Tarayıcı demosu için ayrıca `clang` ve `wasm-bindgen-cli 0.2.131`:

```
npm --prefix ui run web:core
npm --prefix ui run web:dev
```

## Göndermeden önce / Before a pull request

```
cargo test --profile hizli --workspace
cargo clippy --workspace --all-targets
cargo fmt
npm --prefix ui run check
```

Değişmez kurallar / Rules that always hold:

- Özgün geometri korunur; motor yalnız döndürür ve taşır. / Original geometry is preserved.
- Bağımsız denetimden geçmeyen yerleşim gösterilmez, dışa aktarılmaz. / A nesting that fails the independent check is never shown or exported.
- Makine kodu geri okunup yolla karşılaştırılmadan yazılmaz. / Machine code is read back and compared with the toolpath before it is written.
- `crates/` içinde Tauri tipi olmaz; dosya yalnız kullanıcının eklediği hedefe gider, telemetri eklenmez. Makineyi başlatan, durduran veya hareket ettiren istek eklenmez; atölye ekranı yalnız kayıt tutar, kaydı kimin girdiği saklanmaz. / No Tauri types in `crates/`; files go only to targets the user added; no telemetry; no request that starts, stops or moves a machine.
- Yeni metin Türkçe, İngilizce ve Almanca birlikte eklenir (`ui/src/texts`, `crates/app/src/messages.rs`). / New texts are added in Turkish, English and German.

## Lisans / Licence

Katkın GPL-3.0-only ile yayımlanır. Başka projeden kod alıyorsan lisansı GPL-3.0 ile uyumlu olmalı; dosya başlığını koru ve bileşeni `node tools/notices.mjs` ile bildirimlere ekle. / Your contribution is released under GPL-3.0-only. Code taken from other projects must be GPL-3.0 compatible; keep its header and refresh the notices.

Bir ekip üyesi her katkıyı inceler. / Every contribution is reviewed by a maintainer.
