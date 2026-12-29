# Microsoft Store gönderim dosyası

Metinler ve görseller hazır; Partner Center hesabı doğrulanınca buradan kopyalanır.

| Dosya | İçerik |
|---|---|
| [tr.md](tr.md) | Türkçe mağaza metinleri |
| [en.md](en.md) | İngilizce mağaza metinleri |
| [de.md](de.md) | Almanca mağaza metinleri |
| `gorsel/tr/`, `gorsel/en/`, `gorsel/de/` | Sekizer ekran görüntüsü, 2880 × 1620 PNG |
| `gorsel/simge-300.png` | 1:1 App tile icon |
| `gorsel/afis-1920.png` | 16:9 Super hero art (yazısız) |

Paketin kendisi: [YAYIN.md, 7. bölüm](../YAYIN.md#7-microsoft-store).

## Sıra

1. SmartNestPro adını ayır. "Product identity" sayfasındaki üç değeri `apps/desktop/msix/kimlik.json` dosyasına yaz.
2. Paketi yeniden derle. Eski paket yeni tasarımı içermez.
3. Aşağıdaki değerleri gir, metinleri ve görselleri dil dil ekle.
4. Yaş sorularını ve sözleşmeyi hesap sahibi yanıtlar.

## Properties

| Alan | Değer |
|---|---|
| Category | Business |
| Secondary category | Productivity |
| Personal information | Yes (müşteri ve firma bilgisi bilgisayarda saklanır) |
| Privacy policy | Aşağıdaki metni yapıştır |
| Website | https://www.ubden.com/services/software-development/products/smartnestpro |
| Support contact | support@ubden.com |

Fiyat: Free. Ek satın alma yok.

## Privacy policy

Bu metni bir hukukçu okumadı.

```
SmartNestPro privacy policy
Last updated: 29 December 2026

SmartNestPro is a desktop application for cutting layout nesting, published by Ubden®.

What the app stores
The app stores what you type or open in it: drawings, projects, settings, your company details, and the customers, orders, quotes and stock records you create. These records can contain personal information, such as the name, telephone number, e-mail address or postal address of a customer contact.

Where it is stored
Everything is stored on your own computer. We do not receive it, cannot see it and do not share it with anyone. The app has no account, no usage tracking and no advertising.

Internet use
The version from the Microsoft Store does not contact us, and contacts another server only if you add it as a machine, partner, printer or ERP system. Microsoft delivers its updates. If you click a link in the app, such as our website or the source code page, your browser opens it and that website's own privacy policy applies. The app draws its window with Microsoft Edge WebView2, a Microsoft component of Windows that is covered by Microsoft's own privacy statement.

Sending files
If you add a machine, a partner or a label printer, the app sends the files you choose to the address you entered, and nowhere else. A package for a partner contains no prices, and customer names only if you turn them on. Passwords are kept in Windows Credential Manager. The receiving side handles the files under its own rules.

Shop floor screen
If you turn on the shop floor screen, the app serves a small page on your local network. Only phones, tablets and TVs that you approve can see it, and nothing goes to the internet. Cutting, stop and scrap records are kept per machine; who made an entry is not stored. You decide in the app how long records are kept.

Machine status
If you turn on status reading for a machine or a power meter, the app reads its state, the name of the running program, its progress and its electricity from the address you entered. It sends the machine no commands. The records stay on your computer, per machine; who works at the machine is not read.

ERP connection
If you connect an ERP system, the app reads orders, customer names, drawings and sheet stock from the address you entered. If you turn on writing, it sends good and scrapped quantities, material used, remnants, times and the nesting report to the same address. The key is kept in Windows Credential Manager. Your ERP provider handles the data under its own rules.

Your control
You can change or delete the records in the app at any time. If you uninstall the app, Windows deletes its settings, orders and stock records. Project files and documents that you saved in your own folders stay until you delete them.

Contact
support@ubden.com

---

SmartNestPro gizlilik politikası
Son güncelleme: 29 Aralık 2026

SmartNestPro, Ubden® tarafından yayımlanan bir kesim yerleşimi programıdır.

Program neyi saklar
Yazdıklarını ve açtıklarını saklar: çizimler, projeler, ayarlar, firma bilgilerin ve oluşturduğun müşteri, sipariş, teklif ve stok kayıtları. Bu kayıtlarda bir müşteri yetkilisinin adı, telefonu, e-postası veya adresi gibi kişisel bilgiler bulunabilir.

Nerede saklar
Hepsi senin bilgisayarında durur. Bize ulaşmaz, biz göremeyiz ve kimseyle paylaşmayız. Programda hesap, kullanım izleme ve reklam yoktur.

İnternet kullanımı
Microsoft Store sürümü bize bağlanmaz; başka bir sunucuya da ancak sen onu makine, ortak, yazıcı veya ERP olarak eklersen bağlanır. Güncellemeleri Microsoft dağıtır. Programdaki bir bağlantıya tıklarsan sayfayı tarayıcın açar ve o sitenin kendi gizlilik politikası geçerli olur. Program penceresini Microsoft'un Windows bileşeni olan Microsoft Edge WebView2 ile çizer; bu bileşen için Microsoft'un gizlilik bildirimi geçerlidir.

Dosya gönderme
Bir makine, ortak veya etiket yazıcısı eklersen program, seçtiğin dosyaları yalnız yazdığın adrese gönderir. Ortağa giden pakette fiyat bulunmaz; müşteri adları yalnız sen açarsan girer. Parolalar Windows Kimlik Bilgisi Yöneticisi'nde durur. Dosyayı alan taraf onu kendi kurallarına göre işler.

Atölye ekranı
Atölye ekranını açarsan program yerel ağında küçük bir sayfa sunar. Sayfayı yalnız senin onayladığın telefon, tablet ve televizyonlar görür; internete bir şey gitmez. Kesim, duruş ve bozulma kayıtları makine başına tutulur, kaydı kimin girdiği saklanmaz. Kayıtların süresini programda sen belirlersin.

Makinenin durumu
Bir makinenin veya akım ölçerin durumunu okumayı açarsan program yazdığın adresten durumu, çalışan programın adını, ilerlemeyi ve elektriği okur. Makineye komut göndermez. Kayıtlar makine başına, senin bilgisayarında kalır; makinede kimin çalıştığı okunmaz.

ERP bağlantısı
Bir ERP bağlarsan program yazdığın adresten siparişleri, müşteri adlarını, çizimleri ve plaka stoğunu okur. Yazmayı açarsan kesilen ve bozulan adedi, kullanılan malzemeyi, artığı, süreyi ve yerleşim raporunu aynı adrese gönderir. Anahtar Windows Kimlik Bilgisi Yöneticisi'nde durur. ERP sağlayıcın veriyi kendi kurallarına göre işler.

Senin denetimin
Kayıtları programda istediğin zaman değiştirebilir veya silebilirsin. Programı kaldırırsan Windows ayarlarını, siparişlerini ve stok kayıtlarını siler. Kendi klasörlerine kaydettiğin proje ve belgeler, sen silene kadar kalır.

İletişim
support@ubden.com
```

## runFullTrust gerekçesi

```
SmartNestPro is a classic Win32 desktop application (Rust and WebView2) packaged as MSIX. It needs runFullTrust to open and save drawings and documents in folders the user chooses, and to run its bundled nesting solvers as separate processes. It does not need administrator rights and installs no drivers or services.
```

## Notes for certification

```
No account, sign-in or internet connection is needed.

1. Start the app and choose a language and unit. Choose "Sheet metal" and a machine. Company details can be left empty.
2. Choose "Try a sample job". The app opens a ready-made job and nests it.
3. Press Ctrl+E to see the export window (DXF, PDF, labels, machine code).

While it nests, the app starts copies of its own executable and the bundled snp-saw.exe as solver processes. They end when the search ends.
```
