# Değişiklikler / Changelog

## 1.4.1

Üst çubuk dar pencerede taşmıyor, tarayıcı demosu doğrudan örnek işle açılıyor. / The top bar no longer runs off a narrow window, and the browser demo opens straight into the sample job.

**Türkçe**

- Üst çubuk dar pencerede taşmıyor: "Yeni sürüm" düğmesi veya rozetler çıkınca önce yazılar kısalır, yine sığmazsa çubuk iki sıra olur. "Dışa aktar" ve ayarlar hep görünür kalır.
- Tarayıcı demosu karşılama adımlarını sormaz; önceki ziyaretten kalan örnek yerine yeni örnek işi yerleştirir. Kendi yüklediğin çizim yine geri gelir.

**English**

- The top bar no longer runs off a narrow window: when the "New version" button or badges appear, labels shorten first and then the bar takes two rows. Export and settings always stay visible.
- The browser demo skips the welcome steps and nests the new sample job instead of the sample left from your last visit. A drawing you added yourself still comes back.

## 1.4.0

Yerleşim makineye, ortağa ve etiket yazıcısına programdan çıkmadan gider; atölye telefondan, tabletten ve duvar televizyonundan izlenir; makinenin durumu kendiliğinden okunur; sipariş ERP'den gelir, sonuç ERP'ye döner. / Send a nesting to the machine, a partner or a label printer without leaving the app, follow the shop floor on a phone, a tablet or a wall TV, read the state of your machines, take orders from your ERP and send the results back.

**Türkçe**

- Yeni **Makineler** sayfası: birden çok makine; her birinin kesim ayarı, bağlantısı ve dosya adı kuralı ayrıdır. Bugünkü makinen ve ayarların ilk kayıt olur.
- Gönderme yolları: klasör ve ağ paylaşımı (NAS), FTP, FTPS, SFTP, FluidNC, grblHAL, Duet, MASSO Link. Program makineyi başlatmaz, yalnız dosya taşır.
- Dosya geçici adla yazılır, geri okunup karşılaştırılır, sonra adını alır. Var olan dosyanın üstüne sormadan yazılmaz. Ulaşılamayan makine için dosya sırada bekler.
- Yayımlanan programın dosyası revizyonu ve özetiyle saklanır. Makinede eskisi duruyorsa uyarılırsın.
- Ortağa üretim paketi: tek ZIP, program kurmadan tarayıcıda açılır; isteğe bağlı parola ve imza, "teslim aldım" yanıtı.
- Etiketler ağdaki Zebra uyumlu yazıcıya doğrudan basılır.
- Proje kapalıyken "kesildi" işaretlenen plaka, proje açılınca da kesilmiş görünür.
- Bu bağlantılar sahte sunucularla sınandı, gerçek makinede henüz denenmedi.
- Yeni **Atölye** sayfası: her makinenin sırası, süren kesim, yüzdesi, tahmini bitişi ve termini riske giren siparişler; büyük ekran için duvar görünümü.
- Telefon, tablet ve televizyon QR kodla yerel ağdan bağlanır, uygulama kurulmaz. Her cihazı bilgisayarda sen onaylarsın; yetkisi izleyici veya operatördür. Kapalı gelir.
- Operatör kesimin başladığını, durduğunu ve nedenini, bozuk parçayı ve bittiğini kaydeder; artık yeri ve rafıyla stoğa girer. Düğmeler makineyi başlatmaz veya durdurmaz.
- Rapor: çalışma ve duruş süresi, gerçek ÷ tahmini, bozulma ve duruş nedenleri; vardiya girilirse OEE. Kesim kayıtları Excel ve CSV olur.
- Ölçülen kesimlerden süre için düzeltme katsayısı önerilir; onaylarsan sonraki süreler ve teklifler ona göre hesaplanır.
- **Makineleri kıyasla:** aynı işin her makinedeki süresi ve maliyeti yan yana.
- Atölye ekranı tarayıcıda telefon ve tablet boyutlarında sınandı, gerçek telefon ve televizyonda henüz denenmedi.
- Yeni **ERP** sayfası: sipariş, çizim, termin ve plaka stoğu ERP'den gelir; kesilen ve bozulan adet, kullanılan plaka, artık, süre ve yerleşim raporu geri döner.
- Bağlantılar: dosya klasörü (JSON, XML, CSV, Excel), anahtarla açılan yerel API, Odoo 19, ERPNext ve Fulcrum. Sen eklemedikçe hiçbiri çalışmaz.
- Yeni bağlantı deneme kipindedir: ERP'ye yazılacak her kayıt önce gösterilir, yazmayı sen açarsın. Yanıt kaybolsa da aynı kayıt iki kez açılmaz.
- ERP'de değişen adet, termin ve çizim uyarı olarak görünür; yerleşim kendiliğinden değişmez. ERP'nin malzeme kodu bir kez eşlenir.
- "Kesildi"yi geri almak ERP'deki kaydı da geri alır; ERP kaydı kesinleştirdiyse elle düzeltilecek yer yazılır.
- Odoo ve ERPNext bağlantıları gerçek ama boş Odoo 19 ve ERPNext 16 kurulumlarıyla denendi. ERPNext'in iş kartları ve Fulcrum yalnız benzetimle sınandı; Fulcrum "denenmedi" etiketi taşır.
- **Durumu oku:** pano makinenin çalıştığını, beklediğini, boşta veya arızada olduğunu kendisi görür. MTConnect, FluidNC, Duet, MASSO, LinuxCNC ve Shelly akım ölçer. Yalnız okur; makineye komut gitmez. Kapalı gelir.
- **Kesimi kendiliğinden kaydet:** makinedeki program adı gönderilen dosyayla birebir tutunca başlangıç, duruş ve bitiş yazılır. Emin olunamayan yerde ve ayrılacak artık varsa sorulur. Bağlantı kopunca durum "bilinmiyor" olur.
- Shelly ile ölçülen elektrik kesim kaydına ve rapora girer; maliyet ayarındaki güç için düzeltme önerilir.
- grblHAL'ın durumu okunmaz: bunun için bağlanmak bile süren kesimi bitirir. O kartlar için akım ölçer kullan.
- Durum okuma MTConnect'in açık kaynak aracısıyla denendi; öbür yollar sahte cihazlarla sınandı, gerçek makinede henüz denenmedi.
- Yeni örnek iş: 21 değişik şekil (dişli, kelebek, kar tanesi, gitar, çapa…). Tarayıcı demosu bu işle açılır.
- Sürüm numarası 1.0.1'den 1.4.0'a geçti: 1.1, 1.2 ve 1.3 ayrıca yayımlanmadı, hepsi bu sürümdedir. İlk açılışta kayıtların yedeği alınır.

**English**

- New **Machines** page: several machines, each with its own cutting settings, connection and file name rule. Your current machine and settings become the first entry.
- Routes: folder and network share (NAS), FTP, FTPS, SFTP, FluidNC, grblHAL, Duet, MASSO Link. The app never starts a machine, it only carries files.
- A file is written under a temporary name, read back and compared, then gets its name. Existing files are never overwritten without asking. If a machine cannot be reached, the file waits.
- The file of a released program is kept with its revision and checksum. You are warned when an older one is still on the machine.
- Production package for a partner: one ZIP that opens in a browser without installing anything; optional password and signature, and a "received" reply.
- Labels print directly on a Zebra-compatible network printer.
- A sheet marked as cut while its project is closed also shows as cut when the project is opened.
- These connections were tested against simulated servers, not yet on real machines.
- New **Shop floor** page: the queue of each machine, the running cut with percentage and expected finish, and orders at risk; a wall view for a large screen.
- Phones, tablets and a TV connect over the local network with a QR code and no app to install. You approve each device on the computer, as a viewer or an operator. Off by default.
- The operator records when cutting started, stopped and why, scrapped parts and the finish; the remnant enters stock with its location and shelf. The buttons do not start or stop a machine.
- Report: cutting and stopped time, actual ÷ estimated, reasons for scrap and stops; OEE if you enter shift hours. Cutting records export to Excel and CSV.
- Measured cuts suggest a correction factor for times; if you accept it, later times and quotes use it.
- **Compare machines:** time and cost of the same job on each machine, side by side.
- The shop floor screen was tested in a browser at phone and tablet sizes, not yet on a real phone or TV.
- New **ERP** page: orders, drawings, due dates and sheet stock come from the ERP; good and scrapped quantities, sheets used, remnants, times and the nesting report go back.
- Connections: file folder (JSON, XML, CSV, Excel), a local API opened with a key, Odoo 19, ERPNext and Fulcrum. None of them runs unless you add it.
- A new connection starts as a trial: every record is shown before it is written, and you turn writing on. Even if an answer is lost, the same record is not created twice.
- Quantities, due dates and drawings changed in the ERP show up as warnings; the nesting never changes by itself. Each material code of the ERP is mapped once.
- Undoing "Cut" also undoes the record in the ERP; if the ERP has made it final, you are told what to correct by hand.
- The Odoo and ERPNext connections were tried with real, empty installations of Odoo 19 and ERPNext 16. Job cards in ERPNext and Fulcrum were only tested against a simulation; Fulcrum carries the label "untried".
- **Read status:** the board sees by itself whether a machine is running, waiting, idle or in fault. MTConnect, FluidNC, Duet, MASSO, LinuxCNC and a Shelly power meter. It only reads; no command goes to the machine. Off by default.
- **Record cutting by itself:** when the program name on the machine is exactly the file that was sent, the start, stops and finish are recorded. Where it cannot be sure, or a remnant has to be kept, it asks. If the connection drops, the state becomes "unknown".
- Electricity measured with a Shelly is stored with each cut and in the report, and a correction for the power in the cost settings is suggested.
- The status of grblHAL is not read: merely connecting for it ends a running job. Use a power meter for those boards.
- Status reading was tried with the open-source MTConnect agent; the other routes were tested against simulated devices, not yet on real machines.
- New sample job: 21 different shapes (gear, butterfly, snowflake, guitar, anchor…). The browser demo opens with it.
- The version goes from 1.0.1 to 1.4.0: 1.1, 1.2 and 1.3 were not released separately, everything is in this one. Your records are backed up the first time it opens.

## 1.0.1

Almanca, daha hızlı maliyet hesabı, ekran kartı olmadan çizim ve Windows paketinde iki küçük düzeltme. / German, faster costing, drawing without a graphics card, and two small fixes in the Windows package.

**Türkçe**

- Program Almanca da konuşur: arayüz, iletiler, teknik resim, föy, etiket, teklif, liste ve örnek işler. Almanca başlıklı Excel ve CSV listeleri de tanınır.
- Ekran kartı veya WebGL2 kullanılamıyorsa yerleşim yine çizilir; eskiden yalnız "WebGL2" yazıyordu.
- Maliyet ve teklif penceresi çok daha çabuk açılır: 252 parçalık örnek işte ilk açılış 7 saniyeden 1 saniyeye indi. Hesaplanan sayılar değişmedi.
- Tarayıcı demosunun üstünde, demo olduğunu ve ücretsiz tam sürümü gösteren kalıcı bir satır var.
- README artık İngilizce açılır; Türkçesi `README.tr.md`, Almancası `README.de.md`.
- `winget uninstall` programı pencere açmadan, sessizce kaldırır. Projelerin ve ayarların yerinde kalır.
- `snp.exe` ve `snp-saw.exe` dosyalarının özelliklerinde ürün adı ve sürüm yazar.

**English**

- The app now speaks German too: interface, messages, technical drawings, reports, labels, quotes, lists and sample jobs. Excel and CSV lists with German headings are recognised.
- The nesting is drawn even when no graphics card or WebGL2 is available; before, only the word "WebGL2" appeared.
- The cost and quote window opens much faster: in a sample job with 252 parts, the first opening went from 7 seconds to 1. The calculated figures are unchanged.
- The browser demo has a permanent line at the top saying that it is a demo and where to get the free full version.
- The README opens in English; Turkish is in `README.tr.md`, German in `README.de.md`.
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
