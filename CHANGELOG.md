# Değişiklikler / Changelog

## 1.0.1

Windows paketinde iki küçük düzeltme; yerleşim ve çıktılar aynı. / Two small fixes in the Windows package; nesting and output are unchanged.

**Türkçe**

- `winget uninstall` programı pencere açmadan, sessizce kaldırır. Projelerin ve ayarların yerinde kalır.
- `snp.exe` ve `snp-saw.exe` dosyalarının özelliklerinde ürün adı ve sürüm yazar.

**English**

- `winget uninstall` removes the program silently, without opening a window. Your projects and settings stay.
- The file properties of `snp.exe` and `snp-saw.exe` show the product name and version.

## 1.0.0

İlk kararlı sürüm. Bu depodaki eski web uygulamasının (SmartNest Pro 2.0) yerini bütünüyle yeni bir program aldı. / First stable release. A completely new program replaces the earlier web app in this repository.

**Türkçe**

- macOS (Apple Silicon ve Intel) ve Linux paketleri: DMG, AppImage, DEB, RPM.
- Windows için internetsiz kurulum ve kurulumsuz sürüm.
- Tarayıcı demosu: aynı çekirdek WebAssembly olarak çalışır, dosyalar sayfadan çıkmaz.
- GitHub üzerinden güncelleme: izin verirsen yeni sürümü haber verir, Windows'ta indirip özetini doğrular ve kurar.
- Hakkında sayfası, kullanım koşulları ve lisanslar uygulamanın içinde.
- `snp` komut satırı aracı paketlerle birlikte gelir; seçenekleri Türkçe ve İngilizce yazılabilir.
- Deepnest ile 20 işlik ölçüm, yöntemi ve ham verisiyle birlikte `bench` klasöründe.

**English**

- macOS (Apple silicon and Intel) and Linux packages: DMG, AppImage, DEB, RPM.
- Offline setup and a portable version for Windows.
- Browser demo: the same core runs as WebAssembly and files never leave the page.
- Updates through GitHub: with your permission it tells you about new versions; on Windows it downloads, verifies the checksum and installs.
- About page, terms of use and licences inside the app.
- The `snp` command line tool ships with the packages; options can be written in Turkish or English.
- A 20-job measurement against Deepnest, with its method and raw data, is in the `bench` folder.

## 0.9.0

Kesim yolu ve G-code: kerf, giriş ve çıkış, sıra, mikro bağlantı, ortak kesim, benzetim ve dört post. / Toolpaths and G-code: kerf, leads, order, micro-joints, common-line cutting, simulation and four posts.

## 0.7.0

On sektör için hazır ayar, panel testeresi, çubuk, kumaş ve deri; maliyet ve teklif. / Presets for ten trades, panel saw, bar, fabric and leather; costing and quotes.

## 0.5.0

Sipariş, stok, artık, teknik resim, föy, etiket; DWG, PDF, LightBurn ve Excel. / Orders, stock, remnants, technical drawings, reports, labels; DWG, PDF, LightBurn and Excel.

## 0.1.0

DXF ve SVG yerleşimi, `.snest` projesi. / DXF and SVG nesting, `.snest` projects.
