# SmartNestPro kullanım kılavuzu

[English](GUIDE.md) · [Kurulum](../README.tr.md#kurulum) · [Kullanım koşulları](KULLANIM-KOSULLARI.md)

## İlk açılış

Üç kısa adım: dil ve birim, ne kestiğin ve makinen, firma bilgilerin. Firma bilgilerini boş bırakabilirsin; eksik olan, ilk antetli belgede sorulur. **Örnek işle dene** seçilen sektörden hazır bir iş açar ve yerleştirir.

## Bir iş, baştan sona

1. **Çizimleri bırak.** DXF, DWG (beta), SVG, vektör PDF ve AI, LightBurn (beta). Dosyaları ya da klasörü pencereye sürükle. Dosya yerine **Hazır şekil ekle** (Ctrl+D) veya **Parça listesi al** (Ctrl+L, Excel ya da CSV) ile de başlayabilirsin.
2. **Ölçüyü onayla.** Her çizimin gerçek ölçüsü, algılanan birimi ve yapılan onarımlar gösterilir. Yanlışsa tek tıkla ×25,4, ×10 veya ÷25,4. PDF'te bilinen bir uzunluğu yazarak ölçekle.
3. **Plaka ve boşluk.** Sağdaki bölmede plaka ölçüsünü, adedini, parça arasını ve kenar payını ayarla.
4. **Yerleştir** (Ctrl+Enter). İlk sonuç hemen gelir, süre dolana kadar iyileşir. İstediğin an **Durdur** (Esc); en iyi sonuç kalır.
5. **Dışa aktar** (Ctrl+E). DXF, SVG, 1:1 PDF, föy, etiket, kesim listesi, teknik resim veya makine kodu.

Yerleşmeyen parçanın yanında nedeni ve önerisi yazar.

## Yerleşimi elle düzenleme

Parçayı sürükle, **R** ve **E** ile döndür, **P** ile sabitle. **Aramayı sürdür** sabitlenen parçalara dokunmaz, kalanı yeniden yerleştirir. Bir düzenleme denetimi geçmiyorsa kabul edilmez.

## Yöntemler

| Kesim | Yöntem | Ne sağlar |
|---|---|---|
| Lazer, plazma, su jeti, freze | Serbest şekil | Deliğin içine parça, serbest dönüş, düzensiz artık, kusurlu plaka |
| Panel testeresi | Testere | Her kesim plakayı uçtan uca böler; kademe sınırı ve kesim sırası |
| Şerit testere, profil, boru | Çubuk | Uç payı, testere kalınlığı; küçük işlerde sonucun en iyi olduğu kanıtlanır |
| Kumaş, deri | Top ve deri | Tek yön, çizgi ve ekose eşleme, kat, kalite bölgeleri |

## Sipariş, stok, artık

- **Siparişler** (Alt+2): müşteri, termin, parça adetleri. Çizimlerden veya Excel'den sipariş açılır.
- **Stok** (Alt+3): plaka, kalite, döküm no, raf, maliyet. Yerleşim, stoktan plaka seçebilir ve önce artığı kullanır.
- **Yayımla** (Ctrl+R): yerleşimi kesime verir ve plakayı stoktan ayırır. Yayımlanan plaka artık değişmez.
- **Kesildi**: stok düşer, sipariş ilerler, artık numarasıyla stoğa girer. Geri alınabilir.
- **Kütüphane** (Alt+4): revizyonlu parçalar. Revizyon değişince etkilenen yerleşimler işaretlenir.

## Kesim yolu ve makine kodu

> **Post'lar gerçek bir makinede denenmedi.** İlk kodu kuru çalıştırmayla, sonra küçük bir parçayla dene.

1. **Ayarlar → Kesim yolu ve G-kodu**: giriş ve çıkış, sıra, mikro bağlantı, ortak kesim, post.
2. **Ayarlar → Makine ve süre**: malzeme ve kalınlığa göre hız, delme, kerf. SheetCam, Fusion ve QtPlasmaC tabloları içe alınır.
3. Yerleşimde **K**: yolu plakanın üstünde oynatır; sorunlar satır satır listelenir.
4. **Ctrl+G**: kodu yazar. Kod önce geri okunup yolla karşılaştırılır; tutmazsa dosya verilmez.

Hazır post'lar: LinuxCNC / QtPlasmaC, GRBL 1.1, Hypertherm EDGE Connect, genel ISO. Birini kopyalayıp düzenleyebilirsin; küçük bir JavaScript dosyasıdır.

## Makineye ve ortağa gönderme

> **Program yalnız dosya taşır, makineyi başlatmaz.** FluidNC, grblHAL, Duet, MASSO ve ağ yazıcısı bağlantıları gerçek cihazda denenmedi; ilk dosyayı makinede denetle.

1. **Makineler** sayfasında (**Alt+5**) makineni aç. DXF mi kod mu alacağını, yolu ve dosya adı kuralını seç; **Bağlantıyı dene**'ye bas.
2. Yerleşimde **Ctrl+Shift+E** ile gönder. Yayımlanmamış plaka önce yayımlanır; gönderilen dosya numarası ve revizyonuyla saklanır.
3. **Gönderimler** sekmesi neyin nereye, ne zaman gittiğini gösterir. "Gönderildi", kesildi demek değildir.

| Yol | Kimin için |
|---|---|
| Klasör veya ağ paylaşımı | NAS, CypCut / HypCut bilgisayarı, plazma kontrolü, USB bellek |
| FTP, FTPS, SFTP | Dosya sunucusu açık kontroller, uzaktaki ortak |
| FluidNC, grblHAL, Duet, MASSO Link | Küçük CNC ve router |
| Ağ yazıcısı | Zebra uyumlu etiket yazıcısı (ZPL, 9100) |

- Dosya önce geçici adla yazılır, geri okunup karşılaştırılır, sonra asıl adını alır. Bağlantı koparsa makinede yarım program kalmaz.
- Denetleyicisi ad değiştirmeye izin vermeyen küçük makinelerde dosya doğrudan yazılır; yarım kalırsa Gönderimler sayfası söyler.
- Aynı adla başka bir dosya varsa program üstüne yazmaz, sana sorar. Makinedeki eski revizyonu silmez, operatöre sildirmen için uyarır.
- Hedef kapalıysa dosya sırada bekler ve yeniden denenir. Program kapalıyken gönderim yapılmaz; açınca sürer.
- Windows 11, parolasız veya imzasız eski NAS'ı açmayabilir. NAS'ta parolalı oturumu aç ya da FTP kullan; Windows'un güvenliğini düşürme.

**Ortağa üretim paketi:** tek ZIP içinde DXF, üretim föyü, istersen parça çizimleri, etiket ve kod bulunur. Ortak `ONCE-BUNU-AC.html` dosyasını tarayıcıda açar, program kurmaz. Paketi klasöre, sunucuya veya e-posta taslağına koyabilirsin. Ortağın "teslim aldım" dosyasını **Gönderimler → Yanıt dosyası aç** ile içeri al. Fiyat pakete hiç girmez, müşteri adı yalnız sen açarsan girer.

## Atölye: pano, telefon ve televizyon

> **Bu ekran kayıt tutar, makineyi başlatmaz veya durdurmaz.** "Başladı"ya kesim başlayınca bas; plakayı yükleme süresi ayrıca hesaplanır.

1. **Atölye** sayfasında (**Alt+6**) yayımlanmış plakalar makine makine sıralanır. Bir işe tıklayınca resmi, parçaları ve kesecek makine açılır; sırayı ve makineyi oradan değiştir.
2. Kesim başlayınca **Başladı**, durunca **Durdu** ve nedeni, bitince **Bitti**. Bitti derken artığın yerini ve rafını yaz; plaka stoktan düşer, artık kendi numarasıyla stoğa girer.
3. Bozulan adedi **Bozuk parça** ile yaz. Siparişte ve projede yeniden kesilecekler arasına döner.

**Telefon, tablet, televizyon.** **Cihazlar** sekmesinde atölye ekranını aç, **Cihaz ekle**'ye bas ve kodu telefonun kamerasıyla okut. Cihazda çıkan dört haneli numara bilgisayardakiyle aynıysa onayla. *İzleyici* yalnız panoyu görür, *operatör* kesim kaydı girer. Cihazı istediğin an çıkarabilirsin.

- Uygulama kurulmaz. Cihaz ile bilgisayar aynı yerel ağda olmalı ve SmartNestPro açık kalmalı.
- Windows ağ izni sorarsa **Özel ağlar**'ı seçip izin ver. İptal edersen Windows bağlantıyı engeller; sonradan Windows Güvenlik Duvarı ayarından açılır.
- Telefon ilk açılışta bağlantının gizli olmadığını söyler: yerel adrese hiçbir kurum sertifika vermediği için sertifikayı bilgisayarın kendisi üretir. Devam et ya da uyarıyı kaldırmak için sertifikayı kur; adımlar Cihaz ekle penceresinde yazar.
- Televizyonda sayfayı aç ve **Duvar görünümü**'ne bas. Bilgisayara bağlı ekran için aynı düğme Pano'da vardır.
- Bağlantı koparsa ekran "bilinmiyor" der, makine durdu demez.
- Bu ekran tarayıcıda telefon ve tablet boyutlarında sınandı; gerçek iPhone, iPad, Android ve televizyonda henüz denenmedi.

**Süre tahminini düzelt.** Aynı makinede aynı malzeme ve kalınlıkta en az üç kesim ölçülünce **Rapor** sekmesi düzeltme katsayısı önerir. **Uygula** dersen sonraki süreler ve teklifler buna göre hesaplanır. "Kesime başladım" veya "Bitti" düğmesine geç bastıysan pencerede süre işaretini kaldır; o kesim ölçü sayılmaz. Süre tahminden çok kısaysa işaret kaldırılmış gelir, telefon ise sorar.

**Rapor**, çalışma ve duruş süresini, gerçek ÷ tahmini oranını, bozulanı ve en çok duruş nedenini gösterir. Vardiya saatlerini girersen OEE de görünür. Kesim kayıtları Excel ve CSV olarak kaydedilir. Kaydı kimin girdiği tutulmaz; kayıtlar 24 ay saklanır, süreyi değiştirebilirsin.

**Hangi makinede keseyim?** Maliyet penceresindeki **Makineleri kıyasla**, aynı işin her makinedeki süresini ve maliyetini yan yana gösterir.

## Makinenin durumunu okuma

> **Program yalnız okur; makineyi başlatmaz, durdurmaz, ayarını değiştirmez.** MTConnect yolu açık kaynak aracıyla denendi. Öbür yollar cihazların kaynak koduna ve belgesine göre yazıldı, gerçek cihazda henüz denenmedi.

1. **Makineler** sayfasında makineni aç. **Durumu oku** bölümünde nereden okunacağını seç, adresi yaz ve **Dene**'ye bas; ne okunduğu hemen görünür.
2. Pano, telefon ve televizyon makinenin çalıştığını, beklediğini, boşta veya arızada olduğunu gösterir.
3. İstersen **Kesimi kendiliğinden kaydet**'i aç. Makinede çalışan programın adı gönderdiğin dosyayla birebir tutunca başlangıcı, duruşu ve bitişi program yazar.

| Nereden | Ne gerekir | Ne okunur |
|---|---|---|
| MTConnect aracısı | Adres ve kapı; makine üreticisi veya servisi verir | Durum, program, satır, bitiş |
| FluidNC | Telnet ve web kapısı açık | Durum, program, yüzde, bitiş |
| Duet (RepRapFirmware 3) | Web sayfasının adresi, varsa parolası | Durum, program, yüzde, bitiş |
| MASSO | MASSO Link bu bilgisayarda açık | Durum, program, yüzde, bitiş |
| LinuxCNC | `linuxcncrsh` çalışıyor | Durum, program, satır; bittiğini sen onaylarsın |
| Shelly akım ölçer | Makinenin beslemesine bağlı ölçer | Çalışıyor veya boşta, elektrik; hangi plaka olduğunu bilemez |

- **"Kesildi" ne zaman kendiliğinden yazılır?** Program adı birebir tutar, dosya sonuna kadar gider ve ayrılacak artık yoksa. Öbür durumlarda pano "Bu plaka bitti mi?" diye sorar.
- **Bağlantı kopunca** pano "bilinmiyor" der; "durdu" demez ve kesimi bitirmez. Başı veya sonu görülmeyen kesimin süresi ölçü sayılmaz.
- **grblHAL ve başka GRBL kartlarının durumu okunmaz.** grblHAL'da bunun için bağlanmak (Telnet, WebSocket) bile süren kesimi bitirir. Dosya gönderme başka bir yol kullanır. USB ile bağlı kartlar da okunmaz.
- **Durumu okunamayan makinede** (CypCut / HypCut lazer, birçok plazma, grblHAL) Shelly akım ölçer kullan. Ölçeri elektrikçi bağlasın. "Çalışıyor sayılacak güç" için boştaki ve kesimdeki gücün arasında bir değer yaz.
- **LinuxCNC'de dikkat:** `linuxcncrsh` kapısı, bağlanan herkese makineyi yönetme izni de verir. Parolalarını değiştir ve güvenlik duvarında kapıyı yalnız bu bilgisayara aç.
- **Elektrik.** Bir Shelly makinenin beslemesini ölçüyorsa her kesimin elektriği kaydedilir. En az üç kesim ölçülünce **Rapor**, maliyet ayarındaki gücü düzeltmeyi önerir.
- Okuma yalnız program açıkken yapılır.

## ERP bağlantısı

> **Önce deneme kipi.** Yeni bağlantı ERP'ye hiçbir şey yazmaz; ne yazacağını **Giden sonuçlar**'da gösterir. İlk birkaç işte oraya bak, doğruysa "Sonuçları ERP'ye yaz"ı aç.

Sipariş ERP'den gelir; kesilen ve bozulan adet, kullanılan plaka, artık ve süre geri döner. **ERP** sayfasını **Alt+7** açar.

| Bağlantı | Gelen | Giden |
|---|---|---|
| Dosya klasörü | JSON, XML, CSV, Excel | JSON, XML veya CSV, yerleşim raporu |
| Yerel API | Betiğin gönderdiği ileti | Betiğin okuduğu ileti |
| Odoo 19 ve sonrası | Üretim emri, çizim, plaka stoğu | Üretilen adet, kullanılan malzeme, not ve rapor |
| ERPNext | İş emri, reçete, çizim, plaka stoğu | Üretim kaydı (gerçek tüketimle), iş kartı, rapor |
| Fulcrum | Kesim bekleyen işler, çizim, plaka stoğu | Yerleşim, kesim, süre, artık |

1. **Bağlantı ekle**, türünü seç. ERP'nin adresini ve anahtarını kendin yaz; anahtar işletim sisteminin parola kasasında durur. **Bağlantıyı dene** kaç açık emir gördüğünü söyler.
2. **Malzeme eşleme** sekmesinde ERP'nin malzeme kodunu bir kez tanıt: hangi malzeme, kalite, kalınlık ve plaka ölçüsü. Programın tahmini hazır gelir, denetleyip kaydet.
3. Siparişler **Siparişler** sayfasında "ERP" etiketiyle görünür. Çizimi gelmeyen satıra kütüphaneden parça seç. Sonrası her zamanki gibi: yerleştir, yayımla, kes.
4. **Giden sonuçlar**'da her plakanın bildirimi ve ERP'de ne yapıldığı yazar. Gitmeyen bildirimin nedeni yanındadır; **Yeniden dene** aynı kaydı ikinci kez açmaz.

- **Her alanın tek sahibi var.** Sipariş, adet, termin ve stok sayısı ERP'nindir, burada değiştirilmez. Çizim, yerleşim ve ölçülen kullanım programındır.
- **ERP'de değişen sipariş** uyarı olarak görünür. Yerleşim kendiliğinden değişmez.
- **"Kesildi"yi geri alırsan** ERP'deki kayıt da geri alınır. ERP kaydı kesinleştirdiyse program bunu değiştirmez, elle düzeltmen gerekeni yazar. Yanlış basmalara karşı **Kesimden sonra bekle** süresi verebilirsin.
- **API'si olmayan ERP** için dosya klasörü yeter. Alanlar ve örnekler: [alışveriş biçimi](ALISVERIS.md).
- Alışveriş yalnız program açıkken yürür; kapalıyken biriken, açılınca gider.
- **Nasıl denendi:** Odoo 19 ve ERPNext 16 gerçek ama boş kurulumlarla; ERPNext'in iş kartları ve Fulcrum yalnız benzetimle. Denenmeyen bağlantı programda "denenmedi" etiketi taşır.

## Maliyet ve teklif

**Ctrl+Q**: malzeme, süre, artık alacağı, işçilik, ek işlemler, genel gider, kâr ve KDV. Tutarın üstüne gelince hesabı görünür. **Teklif** sekmesinden numaralı PDF çıkar. Süreler makine hızına bağlı tahmindir.

## Dosyalar ve yedek

- Proje `.snest` tek dosyadır; çizimleri de içinde taşır.
- Ayarlar, stok ve siparişler şu klasördedir. Yedek almak için uygulamayı kapatıp klasörü kopyala.

| Sistem | Klasör |
|---|---|
| Windows | `%LOCALAPPDATA%\org.smartnestpro.app` |
| macOS | `~/Library/Application Support/org.smartnestpro.app` |
| Linux | `~/.local/share/org.smartnestpro.app` |

Uygulama beklenmedik biçimde kapanırsa kaydedilmemiş iş bir sonraki açılışta geri sunulur.

## Güncelleme

**Ayarlar → Hakkında**: sürüm numarası ve **Şimdi denetle**. İzin verirsen açılışta GitHub'a son sürüm sorulur. Windows'ta yeni sürüm uygulamanın içinden iner, denetlenir ve kurulur; macOS ve Linux'ta indirme sayfası açılır. Ayarların ve kayıtların korunur.

## Komut satırı

```
snp parcalar/ --plaka 3000x1500x2 --ara 5 --kenar 10 --sure 30 --cikti yerlesim.dxf
```

`snp --yardim` bütün seçenekleri yazar. Bütün parçalar yerleşmezse çıkış kodu 2'dir.

## Kısayollar

**Ctrl+K** bütün komutları arar; her komutun yanında kısayolu yazar. macOS'ta Ctrl yerine ⌘ kullanılır.

## Sık sorulanlar

**DWG açılmıyor.** Dosyayı DXF olarak kaydedip yeniden dene; DWG desteği beta aşamasındadır.
**Bir çizim parça vermiyor.** Kesim çizgisi kapalı değildir. Çizim ayrıntısında açık uçları gör, boşluğu **Kapat** de.
**Yazılar kesim çizgisi olmuyor.** DXF'teki TEXT nesneleri çevrilmez. Çizim programında yazıyı eğriye çevir.
**Linux'ta pencere boş.** Uygulamayı `WEBKIT_DISABLE_DMABUF_RENDERER=1` ortam değişkeniyle başlat.
