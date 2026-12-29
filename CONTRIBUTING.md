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

ERP bağlantısını değiştirdiysen boş bir Odoo veya ERPNext ile de dene; adres verilmezse bu iki test atlanır. / If you changed an ERP connector, also try it with an empty Odoo or ERPNext; without an address these two tests are skipped. `.github/workflows/erp.yml` ikisini de kurar / sets up both.

```
SNP_ODOO_URL=… SNP_ODOO_DB=… SNP_ODOO_KEY=… cargo test --profile hizli -p snp-app --test erp real_odoo
SNP_ERPNEXT_URL=… SNP_ERPNEXT_USER=… SNP_ERPNEXT_SECRET=… cargo test --profile hizli -p snp-app --test erp real_erpnext
```

MTConnect okumasını değiştirdiysen [açık kaynak aracıyla](https://github.com/mtconnect/cppagent/releases) da dene; yolu verilmezse bu test atlanır. / If you changed the MTConnect reader, also try it with the [open-source agent](https://github.com/mtconnect/cppagent/releases); without its path this test is skipped.

```
SNP_MTCONNECT=…/bin/agent cargo test --profile hizli -p snp-link --test mtconnect
```

Değişmez kurallar / Rules that always hold:

- Özgün geometri korunur; motor yalnız döndürür ve taşır. / Original geometry is preserved.
- Bağımsız denetimden geçmeyen yerleşim gösterilmez, dışa aktarılmaz. / A nesting that fails the independent check is never shown or exported.
- Makine kodu geri okunup yolla karşılaştırılmadan yazılmaz. / Machine code is read back and compared with the toolpath before it is written.
- `crates/` içinde Tauri tipi olmaz; dosya yalnız kullanıcının eklediği hedefe gider, telemetri eklenmez. ERP'ye deneme kipinde hiçbir şey yazılmaz, aynı kayıt iki kez açılmaz. Makineyi başlatan, durduran veya hareket ettiren istek eklenmez; atölye ekranı yalnız kayıt tutar, kaydı kimin girdiği saklanmaz. Durum okuyan bağdaştırıcı, dosyasının başında yazılı sorulardan başkasını sormaz. / No Tauri types in `crates/`; files go only to targets the user added; no telemetry; a trial writes nothing to an ERP and no record is created twice; no request that starts, stops or moves a machine; a status reader asks only the questions listed at the top of its file.
- Yeni metin Türkçe, İngilizce ve Almanca birlikte eklenir (`ui/src/texts`, `crates/app/src/messages.rs`). / New texts are added in Turkish, English and German.

## Lisans / Licence

Katkın GPL-3.0-only ile yayımlanır. Başka projeden kod alıyorsan lisansı GPL-3.0 ile uyumlu olmalı; dosya başlığını koru ve bileşeni `node tools/notices.mjs` ile bildirimlere ekle. / Your contribution is released under GPL-3.0-only. Code taken from other projects must be GPL-3.0 compatible; keep its header and refresh the notices.

Bir ekip üyesi her katkıyı inceler. / Every contribution is reviewed by a maintainer.
