# Yayın hazırlama

## 1. Sürümü yükselt

`Cargo.toml`, `ui/package.json` ve `ui/package-lock.json` içindeki sürümü ve `CHANGELOG.md` bölümünü güncelle. `node tools/notices.mjs` ile üçüncü taraf bildirimlerini yenile.

Üç README'de özellik tablosunun altında, son özelliklerin indirilebilen sürümde bulunmadığını söyleyen not durur. O özellikleri içeren sürümde notu kaldır.

## 2. Paketleri derle

`hazirlik/…` adlı bir dala göndermek testleri ve bütün paketleri derler. "Paketler" iş akışı her paketi kurup açar; ekran görüntüleri `deneme-*` dosyalarındadır.

## 3. Taslak yayın

```
git tag v1.0.0
git push origin v1.0.0
```

İş akışı paketleri, `SHA256SUMS.txt` dosyasını ve derleme kanıtını içeren **taslak** bir yayın açar. Kontrol ettikten sonra GitHub'da elle yayımla. Uygulamalar yeni sürümü ancak o zaman görür.

## 4. Demo sayfası

Adres: https://ubden.github.io/smartnestpro/. Pages kaynağı "GitHub Actions" olarak ayarlıdır. Demoyu yenilemek için "Demo sayfası" iş akışını elle başlat; yeni sürüm yayımlamak demoyu kendiliğinden değiştirmez.

## 5. winget

Yayın iş akışının `winget` dosyasında hazır bildirimler vardır. Yayım tamamlandıktan sonra en yeni winget ile Windows'ta dene, sonra gönder. Paketler imzasızken `winget install --manifest` SmartScreen onayı sorar. `winget uninstall`, kurulumun yazdığı `QuietUninstallString` sayesinde pencere açmaz (1.0.1 ve sonrası).

```
winget validate --manifest manifests\u\Ubden\SmartNestPro\1.0.0
winget install --manifest manifests\u\Ubden\SmartNestPro\1.0.0
```

Göndermek için [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) deposuna yalnız bu dört dosyayla çekme isteği açılır. İlki: [1.0.0](https://github.com/microsoft/winget-pkgs/pull/518972). Depo son bildirim şemasını ister; `tools/paket/winget.mjs` içindeki `schema` değerini önce [şema klasörüyle](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema) karşılaştır.

## 6. SignPath başvurusu

Koşullar: https://signpath.org/terms.html (27 Aralık 2026'da okundu). Başvuru ancak **ilk yayından sonra** yapılabilir, çünkü projenin imzalanacak biçimde yayımlanmış olması istenir.

| Koşul | Durum |
|---|---|
| OSI onaylı lisans, ticari çift lisans yok | GPL-3.0-only |
| Kapalı bileşen yok | Var olanların hepsi açık kaynak; WebView2, sistem bileşenidir ve yalnız internetsiz pakette yer alır |
| Etkin bakım, yayımlanmış sürüm | İlk yayından sonra |
| Ana sayfada ve indirme sayfasında "Code signing policy" | README, [CODE_SIGNING.md](../CODE_SIGNING.md) ve yayın notunun sonu (`tools/paket/notlar.mjs`) |
| Roller, iki aşamalı doğrulama | Roller yazılı: `ubden` ve `ck-cankurt`. Yazma yetkisi değişince CODE_SIGNING.md de değişmeli. **İki hesapta da iki aşamalı doğrulamanın açık olduğunu kontrol et** |
| Kaldırma, sistem değişikliği uyarısı | Kurulum programı kaldırıcıyı da kurar; yalnız `.snest` ilişkilendirmesi yapar |
| Doğrulanabilir derleme | GitHub Actions; elle hiçbir dosya eklenmez |
| Bilinirlik | SignPath, tanınmayan projeleri geri çevirebilir. Yeni bir proje için en zayıf nokta budur |

Başvuru metni:

> **SmartNestPro** is an open source (GPL-3.0-only) desktop application for cutting layout nesting: sheet metal, panels, fabric, leather and signs. It reads DXF, DWG, SVG and PDF drawings, nests them, and produces drawings, labels, quotes and machine code. It runs entirely on the user's computer.
> Repository: https://github.com/ubden/smartnestpro · Download: https://github.com/ubden/smartnestpro/releases · Code signing policy: https://github.com/ubden/smartnestpro/blob/main/CODE_SIGNING.md
> Built with GitHub Actions (`.github/workflows/paket.yml`). Files to sign: `smartnestpro.exe` and the NSIS installer.

## 7. Microsoft Store

Store, gönderilen MSIX paketini kendi imzasıyla yayımlar; ayrı bir sertifika gerekmez ve SmartScreen uyarısı çıkmaz. Paket Windows SDK ister (`makeappx`, `makepri`):

```
npm --prefix ui run app:build -- --no-bundle
node tools/paket/topla.mjs store
```

Sonuç `dist/paket/SmartNestPro_<sürüm>_x64.msix` dosyasıdır ve imzasızdır; bu hâliyle elle kurulmaz.

- `apps/desktop/msix/kimlik.json` şimdilik deneme değerleri taşır. Göndermeden önce Partner Center'daki "Product identity" sayfasından Name, Publisher ve PublisherDisplayName değerlerini yaz.
- Gönderirken `runFullTrust` için gerekçe istenir: program, dosya açıp kaydeden ve çözücüyü ayrı süreçte çalıştıran sıradan bir Windows masaüstü uygulamasıdır.
- Store sürümünü Store günceller. Program bunu yanındaki `AppxManifest.xml` dosyasından anlar; güncelleme sorusu ve denetimi çıkmaz.
- Store sürümü kaldırılınca Windows ayarları, siparişleri ve stok kayıtlarını da siler. Kaydedilmiş `.snest` dosyaları kalır.
