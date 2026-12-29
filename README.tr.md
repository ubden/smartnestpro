<p align="center"><img src="docs/gorsel/banner.png" alt="SmartNestPro: açık kaynak kesim yerleşimi. Powered by Ubden®" width="100%"></p>

<p align="center">
  <b>Sac, panel, kumaş, deri ve tabela için Top #1 açık kaynak kesim yerleşimi (nesting).</b><br>
  Çizimi bırak, plakaya yerleşsin; teknik resmi, etiketi, teklifi ve makine kodu aynı programdan çıksın. Tamamen kendi bilgisayarında.
</p>

<p align="center">
  <a href="https://github.com/ubden/smartnestpro/releases/latest"><img src="https://img.shields.io/github/v/release/ubden/smartnestpro?label=s%C3%BCr%C3%BCm&color=c2410c" alt="Sürüm"></a>
  <a href="https://github.com/ubden/smartnestpro/actions/workflows/test.yml"><img src="https://github.com/ubden/smartnestpro/actions/workflows/test.yml/badge.svg?branch=main" alt="Testler"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-GPL--3.0-1c2429" alt="Lisans: GPL-3.0"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-59646c" alt="Windows, macOS, Linux">
  <a href="https://www.ubden.com"><img src="https://img.shields.io/badge/Powered%20by-Ubden%C2%AE-1c2429" alt="Powered by Ubden®"></a>
</p>

<p align="center"><a href="https://ubden.github.io/smartnestpro/"><b>Tarayıcıda dene</b></a> · <a href="#kurulum">Kurulum</a> · <a href="docs/KILAVUZ.md">Kılavuz</a> · <a href="https://www.ubden.com/services/software-development/products/smartnestpro">Ürün sayfası</a></p>

<p align="center"><a href="README.md">English</a> · <b>Türkçe</b> · <a href="README.de.md">Deutsch</a></p>

---

![Yerleştirilmiş plaka](docs/gorsel/yerlesim.png)

## Neler yapar

| | |
|---|---|
| **Her çizimi okur** | DXF, DWG (beta), SVG, vektör PDF ve AI, LightBurn (beta), Excel ve CSV parça listesi. Açık uçları ve üst üste çizgileri onarır, gerçek ölçüyü sana onaylatır. |
| **Gerçek şekliyle yerleştirir** | Deliğin içine parça, artığı önce kullanma, kusurlu ve düzensiz plaka, elle taşıma ve sabitleme. Her sonuç ayrı bir denetimden geçmeden gösterilmez. |
| **Kesimine uyar** | Serbest şekil, panel testeresi, çubuk ve profil, kumaş ve deri. On sektör için hazır ayar, malzeme ve örnek iş. |
| **Atölyeyi izler** | Sipariş, stok, artık ve revizyonlu parça kütüphanesi. "Kesildi" deyince stok düşer, artık numarasıyla geri girer. |
| **Belgesini verir** | Antetli teknik resim, yerleşim föyü, kesim listesi, QR ve barkodlu etiket, numaralı teklif. |
| **Makineye konuşur** | Kerf, giriş ve çıkış, sıra, mikro bağlantı, ortak kesim, benzetim. LinuxCNC / QtPlasmaC, GRBL, Hypertherm EDGE Connect ve genel ISO kodu. |
| **İşi yerine ulaştırır** | Dosyayı ağ klasörüne (NAS), FTP / SFTP sunucusuna veya FluidNC, grblHAL, Duet, MASSO denetleyicisine koyar; ortağa programsız açılan tek ZIP verir, etiketi ağdaki Zebra uyumlu yazıcıya basar. Makineyi başlatmaz. |
| **Atölyeyi gösterir** | Telefon, tablet ve duvar televizyonu yerel ağdan bağlanır, uygulama kurulmaz. Sıradaki iş, duruş nedeni, bozulan parça, rafa giren artık ve termini riske giren siparişi gösteren canlı pano. |
| **Makineyi okur** | Makinenin çalıştığını, beklediğini veya arızada olduğunu kendisi görür: MTConnect, FluidNC, Duet, MASSO, LinuxCNC. Program adı gönderdiğin dosyayla birebir tutunca kesimi kaydeder. Arayüzü olmayan makinede Shelly akım ölçer yeter; ölçülen elektrik maliyete girer. Yalnız okur, makineye komut göndermez. |
| **Makineleri kıyaslar** | Aynı işin her makinedeki süresi ve maliyeti yan yana. Gerçek ÷ tahmini süre, duruş ve bozulma raporu; ölçülen kesimlerden süre düzeltmesi önerir, sen onaylarsın. |
| **ERP'ye bağlanır** | Sipariş, çizim ve plaka stoğu ERP'den gelir; kesilen, bozulan, kullanılan ve artan geri döner. Odoo 19, ERPNext ve Fulcrum hazır gelir; öbürleri için [dosya klasörü veya yerel API](docs/ALISVERIS.md) yeter. ERP'de adet değişirse uyarır, yerleşimini kendiliğinden değiştirmez. |

> Son beş satır indirilebilen 1.0.1 sürümünde yok, sıradaki sürümle gelecek.

Sen bir makine, ortak veya yazıcı ekleyip Gönder'e basmadıkça dosyaların bilgisayarından çıkmaz. Atölye ekranını açarsan işleri yalnız onayladığın cihazlar, yalnız yerel ağda görür. ERP bağlantısını da sen eklersin; yalnız yazdığın adresle konuşur. Hesap, abonelik ve reklam yoktur. Türkçe, İngilizce ve Almanca, milimetre ve inç.

<table>
  <tr>
    <td width="50%"><img src="docs/gorsel/kesim-yolu.png" alt="Kesim yolu ve benzetim"><br><b>Kesim yolu.</b> Sırayı, delmeyi ve boş gidişi plakanın üstünde oynat.</td>
    <td width="50%"><img src="docs/gorsel/olcu-onayi.png" alt="Ölçü onayı"><br><b>Ölçü onayı.</b> Yanlış birim malzemeyi ziyan etmeden yakalanır.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/teknik-resim.png" alt="Antetli teknik resim"><br><b>Teknik resim.</b> Ölçüler, delikler ve firma antetin hazır gelir.</td>
    <td><img src="docs/gorsel/maliyet.png" alt="Maliyet ve teklif"><br><b>Maliyet.</b> Her tutarın hesabı açılır, tek tıkla teklife dönüşür.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/atolye-pano.png" alt="Canlı atölye panosu"><br><b>Atölye panosu.</b> Ne kesiliyor, makine gerçekten çalışıyor mu, ne zaman biter.</td>
    <td><img src="docs/gorsel/atolye-telefon.png" alt="Telefonda operatör ekranı"><br><b>Telefonda operatör ekranı.</b> Sıradaki iş, duruş nedeni ve pano; uygulama kurulmaz.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/makineler.png" alt="Makineler sayfası"><br><b>Makineler.</b> Her makinenin bağlantısı, ayarı ve dosya adı kuralı ayrıdır.</td>
    <td><img src="docs/gorsel/makine-kiyasi.png" alt="Makine kıyası"><br><b>Makine kıyası.</b> Aynı iş hangi makinede daha hızlı, hangisinde daha ucuz.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/erp.png" alt="ERP sayfası"><br><b>ERP.</b> Bağlantılar, ERP'de değişen siparişler ve bekleyen sonuçlar.</td>
    <td><img src="docs/gorsel/erp-giden.png" alt="ERP'ye giden sonuçlar"><br><b>Önce deneme.</b> ERP'ye ne yazılacağını, yazılmadan görürsün.</td>
  </tr>
</table>

## Kurulum

Kurmadan önce [tarayıcıda deneyebilirsin](https://ubden.github.io/smartnestpro/). Demo kısıtlı özelliklerle çalışır, dosyaların sayfadan çıkmaz; makine bağlantısı, atölye ekranı ve ERP demoda yoktur. Paketler [son sürüm sayfasında](https://github.com/ubden/smartnestpro/releases/latest).

| Sistem | Dosya | Nasıl |
|---|---|---|
| **Windows** 10, 11, Server 2019+ | `…_x64-setup.exe` | Çift tıkla. Yönetici yetkisi istemez. |
| Windows, internetsiz | `…_x64-offline-setup.exe` | WebView2 bileşeni içindedir. |
| Windows, kurulumsuz | `…_x64-portable.zip` | Klasöre aç, `SmartNestPro.exe` dosyasını çalıştır. |
| **macOS** 12+ | `…_universal.dmg` | Uygulamalar klasörüne sürükle. Apple Silicon ve Intel için tek dosya. |
| **Linux** (Ubuntu 22.04, Debian 12 ve sonrası) | `.AppImage`, `.deb`, `.rpm` | `chmod +x SmartNestPro_*.AppImage`, ardından çalıştır |
| Komut satırı | `snp_…` | `snp parcalar/ --plaka 3000x1500 --cikti yerlesim.dxf` |

**İlk açılışta uyarı görürsen:** paketler henüz imzalı değil.

- **Windows:** "Windows bilgisayarınızı korudu" ekranında *Ek bilgi* → *Yine de çalıştır*.
- **macOS:** uygulamayı bir kez açmayı dene, sonra *Sistem Ayarları → Gizlilik ve Güvenlik → Yine de Aç*.

İndirdiğin dosyayı doğrulamak için `SHA256SUMS.txt` içindeki özetle karşılaştır.

**Güncelleme:** *Ayarlar → Hakkında* sayfası sürümünü gösterir ve yeni sürümü GitHub'dan denetler. İzin vermezsen program kendiliğinden hiçbir yere bağlanmaz.

## Üç adımda ilk yerleşim

1. Çizimleri pencereye bırak.
2. Ölçüleri onayla.
3. Yerleşimi al; süre dolana kadar iyileşir. **Ctrl+E** ile dışa aktar.

Ayrıntılar [kullanım kılavuzunda](docs/KILAVUZ.md).

## Bilmen gerekenler

- **Hazır post'lar gerçek bir makinede denenmedi.** Yazılan kod yazılımla geri okunup yolla karşılaştırılır, ama ilk kesimden önce kuru çalıştırma yap.
- **Makine bağlantıları ve atölye ekranı gerçek cihazda denenmedi.** Bağlantılar sahte sunucularla, atölye ekranı tarayıcıda telefon, tablet ve televizyon boyutlarında sınandı.
- DWG ve LightBurn okuma beta aşamasında.
- Odoo ve ERPNext bağlantıları gerçek ama boş Odoo 19 ve ERPNext 16 kurulumlarıyla denendi. ERPNext'in iş kartları ve Fulcrum bağlantısının tamamı yalnız benzetimle sınandı.
- Teknik resimler ISO 5457, ISO 7200 ve ASME düzeninde hazırlanır; uygunluk belgesi yoktur.
- **Hız yalnız Deepnest ile ölçüldü.** [20 işlik ölçümde](bench/sonuc-deepnest.md) SmartNestPro, Deepnest'in 10 dakikada bulduğu sonuca her işte 30 saniye dolmadan ulaştı; 17 işte bu, Deepnest'ten en az 5 kat önceydi, 3 işte Deepnest daha çabuktu. İki dakikanın sonunda plakadan ortanca %10 daha az yer kullandı. Ticari programlarla karşılaştırma yapmadık.

## Geliştirme

Çekirdek Rust, kabuk Tauri, arayüz React ve WebGL2, veri SQLite. Derleme adımları ve kurallar [CONTRIBUTING.md](CONTRIBUTING.md) içinde.

| Klasör | İçerik |
|---|---|
| `crates/geom`, `crates/import` | Geometri, onarım ve dosya okuma |
| `crates/engine` | Motorlar arası yarış ve bağımsız denetim |
| `crates/cam`, `crates/export` | Kesim yolu, post'lar, belgeler ve etiketler |
| `crates/link` | Makine ve ERP bağlantıları, üretim paketi ve atölye ekranının yerel sunucusu |
| `crates/app`, `crates/cli`, `crates/web` | Uygulama çekirdeği, komut satırı, tarayıcı |
| `ui`, `apps/desktop` | Arayüz ve masaüstü kabuğu |

Yerleştirmede [Nestbolt](https://github.com/skulitom/Nestbolt), [Dunnock](https://github.com/Polhem-AB/dunnock) ve [PackingSolver](https://github.com/fontanf/packingsolver) motorlarını kullanır. Bütün bileşenler ve lisansları: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Lisans ve koşullar

[GPL-3.0](LICENSE) ile özgür yazılımdır: ticari işte de ücretsiz kullanabilir, değiştirebilir, aynı lisansla dağıtabilirsin. Çıktıların tamamen senindir. "Ubden®" ve "SmartNestPro" adları marka olarak lisansın dışındadır. [Kullanım koşulları](docs/KULLANIM-KOSULLARI.md) · [Güvenlik](SECURITY.md) · [Code signing policy](CODE_SIGNING.md)

## Destek

Sorun ve öneri: [GitHub Issues](https://github.com/ubden/smartnestpro/issues) · E-posta: [support@ubden.com](mailto:support@ubden.com) · Web: [www.ubden.com](https://www.ubden.com)

<p align="center"><b>Powered by <a href="https://www.ubden.com">Ubden®</a></b><br><sub>© 2026 Ubden®</sub></p>
