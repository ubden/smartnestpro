# PackingSolver (giyotin çözücüsü)

- Kaynak: https://github.com/fontanf/packingsolver, sürüm `3c25495e` · MIT (`LICENSE`)
- `windows-x64/snp-saw.exe`: `kaynak/` klasöründeki küçük giriş programı ile PackingSolver'ın dikdörtgen giyotin
  kitaplığından bu projede derlendi (MSVC, Release, statik çalışma zamanı).
  SHA-256 `e5ba53ea60d2c44693d842631f190657e80bbca9e10a80ce1fbe4b43842fff07`
- Uygulama onu ayrı bir süreç olarak çalıştırır; ağ kullanmaz, dosya yazmaz. Dosya yoksa kendi giyotin aramamız tek başına çalışır.
- Yayımlanan paketlerdeki dosya her sistemde kaynaktan yeniden derlenir: `node tools/paket/motor.mjs packingsolver`.
  Depodaki Windows dosyası geliştirme içindir ve sürüm bilgisi taşımaz; yayımlananda `kaynak/surum.rc.in` ile
  ürün adı ve uygulamanın sürümü yazar.

## İçine giren kitaplıklar

Lisans metinleri `lisanslar/` klasöründedir.

| Kitaplık | Sürüm | Lisans |
|---|---|---|
| HiGHS (içinde cuPDLP-C, pdqsort, zstr) | 1.16.1 | MIT; ayrıntı `NOTICE.highs` |
| columngenerationsolver | `77d23596` | MIT |
| knapsacksolver | `af3ed689` | MIT |
| localsearchsolver | `237395a1` | MIT |
| mathoptsolverscmake | `70f93928` | MIT |
| multiplechoicesubsetsumsolver | `68a23a3c` | MIT |
| optimizationtools | `f42032fe` | MIT |
| shape | `7df626d1` | MIT |
| subsetsumsolver | `7c9576ac` | MIT |
| treesearchsolver | `b7254420` | MIT |
| nlohmann/json | 3.11.3 | MIT |
| Boost | 1.84.0 | BSL-1.0 |

## Yeniden derleme

PackingSolver'ın kendi CMake dosyası bu kitaplıkları indirir; internet gerekir. Windows'ta kısa bir yapı klasörü seçin
(yollar 260 karakteri aşabiliyor):

```
cmake -S vendor/packingsolver/kaynak -B target/ps -G Ninja -DPACKINGSOLVER=<packingsolver kaynağı> -DCMAKE_BUILD_TYPE=Release
cmake --build target/ps --target snp-saw
```
