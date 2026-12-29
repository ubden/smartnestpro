//! Kullanıcıya giden hata iletileri: ne oldu, neden, ne yapmalı. Her ileti üç dilde
//! yazılmadan derlenmez.
use std::fmt;

use snp_export::frame::Lang;

macro_rules! messages {
    ($($code:ident: $tr:literal, $en:literal, $de:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Code { $($code),* }
        #[cfg(test)]
        const ALL: &[Code] = &[$(Code::$code),*];
        impl Code {
            fn text(self, lang: Lang) -> &'static str {
                match self { $(Self::$code => lang.of($tr, $en, $de)),* }
            }
        }
    };
}

messages! {
    NoPlate: "Plaka yok. Sağdaki Plaka bölümünden en az bir plaka ekle.", "There is no sheet. Add at least one in the Sheets section on the right.", "Es gibt keine Platte. Fügen Sie rechts im Bereich Platten mindestens eine hinzu.";
    NoParts: "Yerleştirilecek parça yok. Bir DXF veya SVG dosyası bırak.", "There are no parts to nest. Drop a DXF or SVG file.", "Es gibt keine Teile zum Verschachteln. Legen Sie eine DXF- oder SVG-Datei ab.";
    NothingFits: "Hiçbir parça plakaya sığmıyor. Plaka ölçüsünü, kenar payını veya dönüş iznini değiştir.", "No part fits on the sheet. Change the sheet size, the edge margin or the allowed rotation.", "Kein Teil passt auf die Platte. Ändern Sie das Plattenmaß, den Randabstand oder die erlaubte Drehung.";
    TooMany: "Bir işte en çok 10.000 parça yerleştirilebilir; şu an {0}. Adetleri azalt veya işi böl.", "A job can hold at most 10,000 parts; this one has {0}. Lower the quantities or split the job.", "Ein Projekt fasst höchstens 10.000 Teile; dieses hat {0}. Verringern Sie die Stückzahlen oder teilen Sie das Projekt.";
    SaveFailed: "Kaydedilemedi: {0}. Klasöre yazma iznin olduğundan ve diskte yer bulunduğundan emin ol.", "Could not save {0}. Check that you can write to the folder and that the disk has space.", "Speichern nicht möglich: {0}. Prüfen Sie, ob Sie in den Ordner schreiben dürfen und auf dem Datenträger Platz ist.";
    OpenFailed: "Açılamadı: {0}. Dosya bozuk veya SmartNestPro projesi değil.", "Could not open {0}. The file is damaged or is not a SmartNestPro project.", "Öffnen nicht möglich: {0}. Die Datei ist beschädigt oder kein SmartNestPro-Projekt.";
    Newer: "Bu proje SmartNestPro'nun daha yeni bir sürümüyle kaydedilmiş. Uygulamayı güncelleyip yeniden aç.", "This project was saved by a newer version of SmartNestPro. Update the app and open it again.", "Dieses Projekt wurde mit einer neueren Version von SmartNestPro gespeichert. Aktualisieren Sie das Programm und öffnen Sie es erneut.";
    FileMissing: "Dosya okunamadı: {0}. Taşınmış, silinmiş veya başka bir program tarafından kilitlenmiş olabilir.", "Could not read {0}. It may have been moved, deleted or locked by another program.", "Die Datei konnte nicht gelesen werden: {0}. Sie wurde vielleicht verschoben, gelöscht oder von einem anderen Programm gesperrt.";
    FileTooBig: "{0} çok büyük ({1} MB); sınır 300 MB. Çizimi parçalara bölüp yeniden dene.", "{0} is too large ({1} MB); the limit is 300 MB. Split the drawing and try again.", "{0} ist zu groß ({1} MB); die Grenze liegt bei 300 MB. Teilen Sie die Zeichnung auf und versuchen Sie es erneut.";
    FileSlow: "Dosya 90 saniyede okunamadı. Kullanılmayan blokları ve yazıları temizleyip yeniden dene.", "The file could not be read within 90 seconds. Remove unused blocks and text and try again.", "Die Datei konnte nicht innerhalb von 90 Sekunden gelesen werden. Entfernen Sie unbenutzte Blöcke und Texte und versuchen Sie es erneut.";
    FileBroken: "Dosya okunurken okuma süreci kapandı; dosya bozuk olabilir. Çizim programında açıp yeniden kaydetmeyi dene.", "The reader stopped while reading this file; it may be damaged. Try opening and saving it again in your CAD program.", "Der Lesevorgang brach bei dieser Datei ab; sie ist vielleicht beschädigt. Öffnen Sie sie im CAD-Programm und speichern Sie sie neu.";
    FileUnread: "Dosya okunamadı ({0}). DXF veya SVG olarak yeniden kaydetmeyi dene.", "The file could not be read ({0}). Try saving it again as DXF or SVG.", "Die Datei konnte nicht gelesen werden ({0}). Speichern Sie sie erneut als DXF oder SVG.";
    AiNotPdf: "Bu Illustrator dosyası PDF uyumlu kaydedilmemiş. Illustrator'da 'PDF Uyumlu Dosya Oluştur' seçeneğiyle veya SVG ya da DXF olarak yeniden kaydet.", "This Illustrator file was saved without PDF compatibility. Save it again with 'Create PDF Compatible File' turned on, or as SVG or DXF.", "Diese Illustrator-Datei wurde ohne PDF-Kompatibilität gespeichert. Speichern Sie sie erneut mit der Option 'PDF-kompatible Datei erstellen' oder als SVG oder DXF.";
    PdfLocked: "PDF parola korumalı. Parolasını kaldırıp yeniden dene.", "The PDF is password protected. Remove the password and try again.", "Die PDF ist mit einem Kennwort geschützt. Entfernen Sie das Kennwort und versuchen Sie es erneut.";
    PdfNoVector: "PDF'te çizgi yok; taranmış resim veya yalnız yazı olabilir. Çizimi DXF olarak iste.", "The PDF has no lines; it may be a scan or text only. Ask for the drawing as DXF.", "Die PDF enthält keine Linien; sie ist vielleicht ein Scan oder reiner Text. Bitten Sie um die Zeichnung als DXF.";
    TableEmpty: "{0} içinde okunacak satır yok.", "There are no rows to read in {0}.", "In {0} gibt es keine lesbaren Zeilen.";
    TableBroken: "Liste okunamadı: {0}. Dosya bozuk veya parola korumalı olabilir. Excel'de XLSX veya CSV olarak yeniden kaydet.", "Could not read the list {0}. It may be damaged or password protected. Save it again as XLSX or CSV.", "Die Liste konnte nicht gelesen werden: {0}. Sie ist vielleicht beschädigt oder kennwortgeschützt. Speichern Sie sie erneut als XLSX oder CSV.";
    NoResult: "Henüz yerleşim yok. Önce Yerleştir'e bas.", "There is no nesting yet. Press Nest first.", "Es gibt noch kein Nesting. Drücken Sie zuerst auf Verschachteln.";
    Stale: "Yerleşim eski: parçalar, plakalar veya ayarlar sonradan değişti. Yeniden yerleştir.", "The nesting is out of date: parts, sheets or settings changed after it was made. Nest again.", "Das Nesting ist veraltet: Teile, Platten oder Einstellungen wurden danach geändert. Verschachteln Sie erneut.";
    Invalid: "Yerleşim son denetimden geçmedi, bu yüzden dışa aktarılmadı ({0}). Yeniden yerleştir.", "The nesting did not pass the final check, so it was not exported ({0}). Nest again.", "Das Nesting hat die Schlussprüfung nicht bestanden und wurde deshalb nicht ausgegeben ({0}). Verschachteln Sie erneut.";
    NotFound: "Bu öğe projede artık yok.", "This item is no longer in the project.", "Dieses Element ist nicht mehr im Projekt.";
    BadNumber: "Geçersiz değer: {0}.", "Invalid value: {0}.", "Ungültiger Wert: {0}.";
    EngineFailed: "Yerleşim motoru hata verdi: {0}", "The nesting engine failed: {0}", "Die Nesting-Berechnung ist fehlgeschlagen: {0}";
    NoTime: "Bu sürede yerleşim bulunamadı. Süreyi uzatıp yeniden dene.", "No nesting was found in this time. Allow more time and try again.", "In dieser Zeit wurde kein Nesting gefunden. Geben Sie mehr Zeit und versuchen Sie es erneut.";
    AllReleased: "Bütün parçalar yayımlanmış plakalarda. Yeni parça ekle veya adedi artır.", "Every part is on a released sheet. Add parts or raise a quantity.", "Alle Teile liegen auf freigegebenen Platten. Fügen Sie Teile hinzu oder erhöhen Sie eine Stückzahl.";
    PinsClash: "Sabit parçalar şimdiki boşluk veya kenar payına uymuyor. Sabitlemeyi kaldır ya da boşluğu eski değerine getir.", "The pinned parts do not meet the current gap or edge margin. Unpin them or restore the old gap.", "Die fixierten Teile halten den aktuellen Teile- oder Randabstand nicht ein. Lösen Sie sie oder stellen Sie den alten Abstand wieder her.";
    NoFold: "{0} bu kenardan açılamıyor: kat kenarı tek parça düz bir çizgi olmalı.", "{0} cannot be unfolded along this side: the fold edge must be one straight line.", "{0} lässt sich an dieser Seite nicht aufklappen: Die Bruchkante muss eine einzige gerade Linie sein.";
    NotBox: "{0} dikdörtgen değil; kenar bandı düşümü ve işleme payı yalnız dikdörtgen parçada hesaplanır.", "{0} is not a rectangle; edge band deduction and machining allowance only work on rectangles.", "{0} ist kein Rechteck; Kantenbandabzug und Bearbeitungszugabe gibt es nur bei Rechtecken.";
    TooThin: "{0} için yazılan pay parçadan büyük.", "The allowance entered for {0} is larger than the part.", "Die für {0} eingetragene Zugabe ist größer als das Teil.";
    MoveBreaks: "Bu değişiklik yapılamıyor: {0}.", "This change is not possible: {0}.", "Diese Änderung ist nicht möglich: {0}.";
    BadFactor: "Ölçülen süre hesaplananla (yaklaşık {0} dk) bağdaşmıyor. Dakika yazdığından ve bütün plakaların toplamını verdiğinden emin ol.", "The measured time does not fit the calculated one (about {0} min). Enter minutes, for all sheets together.", "Die gemessene Zeit passt nicht zur berechneten (etwa {0} min). Geben Sie Minuten an, und zwar für alle Platten zusammen.";
    NoRoom: "Parça buraya sığmıyor ve yakınında boş yer yok.", "The part does not fit here and there is no free space nearby.", "Das Teil passt hier nicht, und in der Nähe ist kein freier Platz.";
    TurnForbidden: "Bu parçanın dönüş kuralı bu açıya izin vermiyor. Sağdaki Dönüş ayarını değiştir.", "This part's rotation rule does not allow that angle. Change the Rotation setting on the right.", "Die Drehregel dieses Teils erlaubt diesen Winkel nicht. Ändern Sie rechts die Einstellung Drehung.";
    NoStock: "{0} plakasından boşta kalmadı: stoktakilerin hepsi ayrılmış veya kesilmiş. Başka plaka seç ya da stoğu düzelt.", "No free {0} sheets are left: all are reserved or cut. Choose another sheet or correct the stock.", "Von {0} ist keine Platte mehr frei: Alle sind reserviert oder geschnitten. Wählen Sie eine andere Platte oder berichtigen Sie das Lager.";
    RemnantUsed: "Bu kesim geri alınamıyor: oluşan {0} artığı başka işte kullanılmış veya silinmiş.", "This cut cannot be undone: its remnant {0} has been used in another job or deleted.", "Dieser Schnitt lässt sich nicht zurücknehmen: Der entstandene Rest {0} wurde in einem anderen Projekt verwendet oder gelöscht.";
    InUse: "{0} silinemiyor: {1} kayıt bunu kullanıyor.", "{0} cannot be deleted: {1} records use it.", "{0} kann nicht gelöscht werden: {1} Datensätze verwenden den Eintrag.";
    NameNeeded: "Ad boş olamaz.", "The name cannot be empty.", "Der Name darf nicht leer sein.";
    Taken: "{0} zaten kayıtlı. Başka bir numara yaz.", "{0} already exists. Use another number.", "{0} gibt es schon. Verwenden Sie eine andere Nummer.";
    ProgramMissing: "{0} programı bu bilgisayarın atölye kaydında yok; başka bilgisayarda yayımlanmış veya Stok sayfasından bırakılmış. Yayımı geri alıp yeniden yayımla.", "Program {0} is not in this computer's shop records; it was released on another computer or freed on the Stock page. Undo the release and release it again.", "Das Programm {0} steht nicht in den Werkstattdaten dieses Rechners; es wurde auf einem anderen Rechner freigegeben oder auf der Seite Lager aufgehoben. Nehmen Sie die Freigabe zurück und geben Sie es erneut frei.";
    ProjectNeeded: "{0} programının dosyası yeniden üretilmeli: makinenin ayarları yayımdan sonra değişti veya dosya bu makine için hiç üretilmedi. {1} projesini açıp yeniden dene.", "The file of program {0} has to be made again: the machine settings changed after the release, or it was never made for this machine. Open the project {1} and try again.", "Die Datei des Programms {0} muss neu erzeugt werden: Die Maschineneinstellungen haben sich nach der Freigabe geändert, oder sie wurde für diese Maschine nie erzeugt. Öffnen Sie das Projekt {1} und versuchen Sie es erneut.";
    MachineActive: "Seçili makine silinemez. Önce başka bir makine seç.", "The machine in use cannot be deleted. Select another machine first.", "Die gewählte Maschine kann nicht gelöscht werden. Wählen Sie zuerst eine andere.";
    LinkNone: "{0} için bağlantı tanımlı değil. Makineler sayfasında kaydı açıp Bağlantı bölümünü doldur.", "{0} has no connection yet. Open it on the Machines page and fill in the Connection section.", "Für {0} ist keine Verbindung eingerichtet. Öffnen Sie den Eintrag auf der Seite Maschinen und füllen Sie den Abschnitt Verbindung aus.";
    LinkUnreachable: "{0} yanıt vermiyor ({2}). Cihazın açık ve aynı ağda olduğunu, adresin doğru yazıldığını denetle.", "{0} does not respond ({2}). Check that it is switched on and on the same network, and that the address is correct.", "{0} antwortet nicht ({2}). Prüfen Sie, ob das Gerät eingeschaltet und im selben Netz ist und ob die Adresse stimmt.";
    LinkAuth: "{0} kullanıcı adını veya parolayı kabul etmedi. Bağlantı ayarında yeniden yaz; ağ klasörüyse önce dosya yöneticisinde açıp oturum aç.", "{0} did not accept the user name or password. Enter them again in the connection settings; for a network folder, open it in your file manager and sign in first.", "{0} hat Benutzername oder Kennwort nicht angenommen. Geben Sie beides in der Verbindung neu ein; einen Netzwerkordner öffnen Sie zuerst im Dateimanager und melden sich dort an.";
    LinkUntrusted: "{0} kimliği daha onaylanmadı veya değişti. Bağlantı ayarında Dene'ye bas ve parmak izini cihazınkiyle karşılaştır: {2}", "The identity of {0} has not been confirmed yet, or it has changed. Press Test in the connection settings and compare the fingerprint with the one on the device: {2}", "Die Identität von {0} ist noch nicht bestätigt oder hat sich geändert. Drücken Sie in der Verbindung auf Testen und vergleichen Sie den Fingerabdruck mit dem des Geräts: {2}";
    LinkInsecure: "{0} güvenli bağlantı vermiyor ({2}). NAS'ta parolalı oturumu ve imzalamayı aç ya da SFTP veya FTPS kullan; bilgisayarının güvenlik ayarını düşürme.", "{0} does not offer a secure connection ({2}). Turn on password sign-in and signing on the NAS, or use SFTP or FTPS; do not lower your computer's security settings.", "{0} bietet keine sichere Verbindung an ({2}). Schalten Sie am NAS Anmeldung mit Kennwort und Signierung ein oder verwenden Sie SFTP oder FTPS; senken Sie nicht die Sicherheit Ihres Rechners.";
    LinkMissing: "{0} içinde hedef klasör bulunamadı ({2}). Bağlantı ayarındaki klasörü düzelt; cihazda kart veya bellek takılı mı bak.", "The target folder was not found on {0} ({2}). Correct the folder in the connection settings and check that the card or USB drive is inserted.", "Der Zielordner wurde auf {0} nicht gefunden ({2}). Berichtigen Sie den Ordner in der Verbindung und prüfen Sie, ob Karte oder USB-Stick eingesteckt ist.";
    LinkDenied: "{0} bu klasöre yazmaya izin vermiyor ({2}). Kullanıcıya yazma izni ver veya başka klasör seç.", "{0} does not allow writing to this folder ({2}). Give the user write permission or choose another folder.", "{0} erlaubt das Schreiben in diesen Ordner nicht ({2}). Geben Sie dem Benutzer Schreibrechte oder wählen Sie einen anderen Ordner.";
    LinkFull: "{0} dolu, dosya gönderilemedi. Orada yer aç ve yeniden dene.", "{0} is full, so the file was not sent. Free some space there and try again.", "{0} ist voll, die Datei wurde nicht gesendet. Schaffen Sie dort Platz und versuchen Sie es erneut.";
    LinkExists: "{0} içinde {1} adıyla başka içerikli bir dosya var; dokunulmadı. Üstüne yazmayı onayla veya başka ad ver.", "{0} already has a file named {1} with different content; it was not touched. Confirm overwriting it or use another name.", "Auf {0} gibt es bereits eine Datei {1} mit anderem Inhalt; sie wurde nicht verändert. Bestätigen Sie das Überschreiben oder wählen Sie einen anderen Namen.";
    LinkOurs: "{0} içinde {1} adıyla daha önce gönderdiğin {2}. revizyon duruyor; dokunulmadı. Üstüne yazmayı onayla veya başka ad ver.", "{0} still has revision {2} of {1}, which you sent earlier; it was not touched. Confirm overwriting it or use another name.", "Auf {0} liegt noch die früher gesendete Revision {2} von {1}; sie wurde nicht verändert. Bestätigen Sie das Überschreiben oder wählen Sie einen anderen Namen.";
    LinkBusy: "{0} şu an dosya almıyor ({2}). Makinenin işi bitince yeniden denenecek.", "{0} is not accepting files right now ({2}). It will be tried again when the machine is free.", "{0} nimmt gerade keine Dateien an ({2}). Es wird erneut versucht, sobald die Maschine frei ist.";
    LinkDamaged: "{0} üzerinden geri okunan dosya gönderilenle aynı değil ({2}); makinede kullanılacak adla bırakılmadı. Bağlantıyı ve belleği denetleyip yeniden dene.", "The file read back from {0} is not the one that was sent ({2}); it was not left under its real name. Check the connection and the storage, then try again.", "Die von {0} zurückgelesene Datei stimmt nicht mit der gesendeten überein ({2}); sie blieb nicht unter ihrem richtigen Namen liegen. Prüfen Sie Verbindung und Speicher und versuchen Sie es erneut.";
    LinkRefused: "{0} dosyayı geri çevirdi: {2}", "{0} rejected the file: {2}", "{0} hat die Datei abgelehnt: {2}";
    LinkAddress: "{0} için adres eksik veya yazımı bozuk ({2}). Bağlantı ayarını açıp düzelt.", "The address of {0} is missing or misspelled ({2}). Correct it in the connection settings.", "Die Adresse von {0} fehlt oder ist falsch geschrieben ({2}). Berichtigen Sie sie in der Verbindung.";
    WatchAuth: "{0} durumunu okumak için verilen parolayı kabul etmedi. Makine ayarındaki Durumu oku bölümünde yeniden yaz.", "{0} did not accept the password for reading its status. Enter it again under Read status in the machine settings.", "{0} hat das Kennwort zum Lesen des Status nicht angenommen. Geben Sie es in den Maschineneinstellungen unter Status lesen neu ein.";
    WatchMissing: "{0}: okunacak makine veya ölçüm kanalı bulunamadı ({1}). Makine ayarında Dene'ye basıp listeden seç.", "{0}: the machine or meter channel to read was not found ({1}). Press Test in the machine settings and choose it from the list.", "{0}: Die zu lesende Maschine oder der Messkanal wurde nicht gefunden ({1}). Drücken Sie in den Maschineneinstellungen auf Testen und wählen Sie sie aus der Liste.";
    WatchRefused: "{0}: bu adresteki cihaz seçilen türden değil veya beklenmeyen yanıt verdi ({1}). Türü, adresi ve kapıyı denetle.", "{0}: the device at this address is not of the chosen kind or gave an unexpected answer ({1}). Check the kind, address and port.", "{0}: Das Gerät unter dieser Adresse ist nicht von der gewählten Art oder hat unerwartet geantwortet ({1}). Prüfen Sie Art, Adresse und Port.";
    FileName: "{0} dosya adı olamaz. Nokta ile başlatma ve / \\ : * ? < > | kullanma.", "{0} cannot be a file name. Do not start with a dot and do not use / \\ : * ? < > |.", "{0} ist kein gültiger Dateiname. Beginnen Sie nicht mit einem Punkt und verwenden Sie nicht / \\ : * ? < > |.";
    RunGone: "Bu plaka artık kesim sırasında değil: kesilmiş, geri alınmış veya bırakılmış. Liste yenilendi.", "This sheet is no longer waiting to be cut: it was cut, undone or freed. The list has been refreshed.", "Diese Platte wartet nicht mehr auf den Zuschnitt: Sie wurde geschnitten, zurückgenommen oder aufgehoben. Die Liste wurde aktualisiert.";
    RunLive: "{0} şu an kesiliyor görünüyor. Önce Atölye sayfasından bitir veya başlangıcını geri al.", "{0} is recorded as being cut right now. Finish it on the Shop floor page or undo its start first.", "{0} wird laut Aufzeichnung gerade geschnitten. Beenden Sie den Schnitt auf der Seite Werkstatt oder nehmen Sie den Start zurück.";
    RunBusy: "{0} üzerinde {1} kesiliyor görünüyor. Önce onu bitir veya başlangıcını geri al.", "{0} is recorded as cutting {1}. Finish that one or undo its start first.", "Auf {0} wird laut Aufzeichnung {1} geschnitten. Beenden Sie das zuerst oder nehmen Sie den Start zurück.";
    BoardPort: "Atölye ekranı {0} numaralı kapıda açılamadı; başka bir program kullanıyor olabilir. Başka bir kapı numarası yaz. ({1})", "The shop floor screen could not open port {0}; another program may be using it. Enter another port number. ({1})", "Der Werkstattbildschirm konnte Port {0} nicht öffnen; vielleicht verwendet ihn ein anderes Programm. Geben Sie eine andere Portnummer ein. ({1})";
    BoardFailed: "Atölye ekranının sertifikası hazırlanamadı: {0}", "The certificate for the shop floor screen could not be created: {0}", "Das Zertifikat für den Werkstattbildschirm konnte nicht erstellt werden: {0}";
    BoardHost: "Adres geçersiz: {0}. Yalnız bilgisayar adı veya 192.168.1.20 gibi bir IP yaz.", "Invalid address: {0}. Enter only a computer name or an IP such as 192.168.1.20.", "Ungültige Adresse: {0}. Geben Sie nur einen Rechnernamen oder eine IP wie 192.168.1.20 ein.";
    BoardShift: "Vardiya saatleri geçersiz. En az bir gün seç; mola vardiyadan kısa olmalı.", "The shift is not valid. Choose at least one day; breaks must be shorter than the shift.", "Die Schicht ist ungültig. Wählen Sie mindestens einen Tag; die Pausen müssen kürzer als die Schicht sein.";
    PairGone: "Bu bağlanma isteğinin süresi doldu. Cihazdan yeniden dene.", "This connection request has expired. Try again on the device.", "Diese Verbindungsanfrage ist abgelaufen. Versuchen Sie es auf dem Gerät erneut.";
    DesktopOnly: "Dosya gönderme tarayıcıdaki demoda çalışmaz. Ücretsiz masaüstü programını indir.", "Sending files does not work in the browser demo. Download the free desktop program.", "Das Senden von Dateien funktioniert in der Browser-Demo nicht. Laden Sie das kostenlose Desktop-Programm herunter.";
    PackageEmpty: "Pakete konacak dosya seçilmedi. DXF, PDF veya başka bir içerik seç.", "No contents are selected for the package. Choose DXF, PDF or another item.", "Für das Paket ist kein Inhalt gewählt. Wählen Sie DXF, PDF oder etwas anderes.";
    PackageBig: "Paket 500 MB'ı geçiyor. Daha az plaka seç veya içeriği azalt.", "The package is larger than 500 MB. Choose fewer sheets or less content.", "Das Paket ist größer als 500 MB. Wählen Sie weniger Platten oder weniger Inhalt.";
    ZipPassword: "{0} için ZIP parolası bu bilgisayarın kasasında yok. Hedefin ayarını açıp yeniden yaz.", "The ZIP password for {0} is not in this computer's keychain. Open the target and enter it again.", "Das ZIP-Kennwort für {0} liegt nicht im Schlüsselbund dieses Rechners. Öffnen Sie das Ziel und geben Sie es neu ein.";
    ReplyUnknown: "Bu dosya, bu bilgisayardan hazırlanan bir paketin yanıtı değil.", "This file is not a reply to a package made on this computer.", "Diese Datei ist keine Antwort auf ein Paket, das auf diesem Rechner erstellt wurde.";
    SheetLocked: "Bu plaka kesildi; değişmez. Önce kesimi geri al.", "This sheet has been cut and cannot change. Undo the cut first.", "Diese Platte ist geschnitten und lässt sich nicht ändern. Nehmen Sie zuerst den Schnitt zurück.";
    LabelField: "Etikette tanınmayan alan: {0}. Kodda yalnız kimlik alanları kullanılabilir ({kimlik}, {no}, {siparis}, {plaka}).", "Unknown label field: {0}. Codes may only hold identity fields ({id}, {code}, {order}, {sheet}).", "Unbekanntes Etikettenfeld: {0}. Codes dürfen nur Kennungsfelder enthalten ({id}, {nummer}, {auftrag}, {platte}).";
    LabelCode: "Kod yazılamadı: {0}", "The code could not be written: {0}", "Der Code konnte nicht geschrieben werden: {0}";
    LabelCount: "Basılacak etiket yok veya çok fazla ({0}); bir seferde en çok 5000 etiket basılır.", "There are no labels to print, or too many ({0}); at most 5000 can be printed at once.", "Es gibt keine Etiketten zu drucken oder zu viele ({0}); auf einmal sind höchstens 5000 möglich.";
    TitleFields: "{0} resminin antetinde {1} zorunlu alan boş. Çıktı penceresinde veya Teknik resim ekranında doldur.", "The title block of {0} has {1} empty required fields. Fill them in the Output window or on the Drawing screen.", "Im Schriftfeld von {0} sind {1} Pflichtfelder leer. Füllen Sie sie im Fenster Ausgabe oder in der Ansicht Technische Zeichnung aus.";
    PostMissing: "{0} post'u bulunamadı. Ayarlar > Kesim yolu ve G-kodu sayfasından bir post seç.", "The post {0} was not found. Choose a post under Settings > Toolpath and G-code.", "Der Postprozessor {0} wurde nicht gefunden. Wählen Sie unter Einstellungen > Schneidweg und G-Code einen aus.";
    PostFailed: "{0} post'u çalışmadı: {1}", "The post {0} failed: {1}", "Der Postprozessor {0} ist fehlgeschlagen: {1}";
    PostUnfit: "{0} post'u bu makine türünü desteklemiyor. Ayarlar > Kesim yolu ve G-kodu sayfasından başka bir post seç.", "The post {0} does not support this machine type. Choose another under Settings > Toolpath and G-code.", "Der Postprozessor {0} unterstützt diese Maschinenart nicht. Wählen Sie unter Einstellungen > Schneidweg und G-Code einen anderen.";
    ErpUnreachable: "{0} bağlantısına ulaşılamadı ({1}). Adresi, ağı veya klasörü denetle.", "Could not reach {0} ({1}). Check the address, the network or the folder.", "{0} ist nicht erreichbar ({1}). Prüfen Sie die Adresse, das Netzwerk oder den Ordner.";
    ErpAuth: "{0} girişi kabul etmedi ({1}). Anahtarı ve kullanıcıyı bağlantı ayarında yeniden yaz.", "{0} did not accept the sign-in ({1}). Enter the key and user again in the connection settings.", "{0} hat die Anmeldung abgelehnt ({1}). Geben Sie Schlüssel und Benutzer in den Verbindungseinstellungen erneut ein.";
    ErpInsecure: "{0} ile güvenli bağlantı kurulamadı ({1}). Adres https ile başlamalı ve sertifikası geçerli olmalı.", "No secure connection to {0} ({1}). The address must start with https and have a valid certificate.", "Keine sichere Verbindung zu {0} ({1}). Die Adresse muss mit https beginnen und ein gültiges Zertifikat haben.";
    ErpMissing: "{0} istenen kaydı veya klasörü bulamadı: {1}", "{0} could not find the record or folder: {1}", "{0} hat den Datensatz oder Ordner nicht gefunden: {1}";
    ErpDenied: "{0} bu işleme izin vermiyor: {1}. ERP'de bu kullanıcının yetkisini denetle.", "{0} does not allow this: {1}. Check this user's permissions in the ERP.", "{0} erlaubt diesen Vorgang nicht: {1}. Prüfen Sie im ERP die Rechte dieses Benutzers.";
    ErpBusy: "{0} şu an yoğun; birazdan kendiliğinden yeniden denenecek. ({1})", "{0} is busy; it will be tried again shortly. ({1})", "{0} ist ausgelastet; es wird in Kürze automatisch erneut versucht. ({1})";
    ErpRefused: "{0} isteği geri çevirdi: {1}", "{0} refused the request: {1}", "{0} hat die Anfrage abgelehnt: {1}";
    ErpDamaged: "{0} beklenmeyen bir yanıt verdi: {1}. Adres ve ERP sürümü doğru mu?", "{0} gave an unexpected answer: {1}. Are the address and the ERP version right?", "{0} hat unerwartet geantwortet: {1}. Stimmen Adresse und ERP-Version?";
    ErpAddress: "{0} adresi veya klasör yolu geçersiz: {1}", "The address or folder path of {0} is not valid: {1}", "Die Adresse oder der Ordnerpfad von {0} ist ungültig: {1}";
    ErpUnsure: "{0} yanıt vermeden bağlantı koptu; kayıt oluşmuş olabilir ({1}). ERP'ye bak: kayıt varsa \"elle işledim\" de, yoksa yeniden dene.", "The connection to {0} broke before it answered; the record may exist ({1}). Look in the ERP: if it is there choose \"Entered by hand\", otherwise try again.", "Die Verbindung zu {0} brach vor der Antwort ab; der Datensatz existiert vielleicht ({1}). Sehen Sie im ERP nach: Ist er da, wählen Sie \"Von Hand erfasst\", sonst versuchen Sie es erneut.";
    ErpBroken: "İleti okunamadı: {0}. Dosya geçerli JSON veya XML olmalı.", "The message could not be read: {0}. It must be valid JSON or XML.", "Die Nachricht konnte nicht gelesen werden: {0}. Sie muss gültiges JSON oder XML sein.";
    ErpForeign: "Bu bir alışveriş iletisi değil (schema: {0}). İlk alan \"schema\": \"{1}\" olmalı.", "This is not an exchange message (schema: {0}). It needs \"schema\": \"{1}\".", "Das ist keine Austauschnachricht (schema: {0}). Nötig ist \"schema\": \"{1}\".";
    ErpNewer: "İleti daha yeni bir biçimle yazılmış: {0}. SmartNestPro'yu güncelle.", "The message uses a newer format: {0}. Update SmartNestPro.", "Die Nachricht verwendet ein neueres Format: {0}. Aktualisieren Sie SmartNestPro.";
    ErpEmpty: "İletide zorunlu alan boş: {0}, {1}.", "A required field is empty in the message: {0}, {1}.", "In der Nachricht ist ein Pflichtfeld leer: {0}, {1}.";
    ErpValue: "İletide geçersiz değer: {0}, {1} = {2}.", "Invalid value in the message: {0}, {1} = {2}.", "Ungültiger Wert in der Nachricht: {0}, {1} = {2}.";
    ErpTwice: "Aynı kimlik iletide iki kez geçiyor: {0}.", "The same id appears twice in the message: {0}.", "Dieselbe Kennung kommt in der Nachricht zweimal vor: {0}.";
    ErpRepeated: "{0} kimlikli ileti daha önce başka içerikle geldi. Değişen sipariş yeni bir ileti kimliğiyle gönderilmeli.", "Message {0} arrived earlier with different content. A changed order needs a new message id.", "Die Nachricht {0} kam schon einmal mit anderem Inhalt. Ein geänderter Auftrag braucht eine neue Nachrichtenkennung.";
    ErpPart: "{0} siparişinin {1} satırındaki {2} parçası iletide yok ve daha önce de gelmemiş.", "Order {0}, line {1}: part {2} is not in the message and has not arrived before.", "Auftrag {0}, Position {1}: Das Teil {2} fehlt in der Nachricht und kam auch früher nicht.";
    ErpDrawing: "İletide adı geçen çizim bulunamadı: {0}. Çizim, iletiyle aynı klasörde olmalı veya iletinin içinde gelmeli.", "The drawing named in the message was not found: {0}. It must be in the same folder or inside the message.", "Die in der Nachricht genannte Zeichnung wurde nicht gefunden: {0}. Sie muss im selben Ordner liegen oder in der Nachricht enthalten sein.";
    ErpDrawings: "{0} içinde {1} parça var; ERP'den gelen çizimde tek parça olmalı. Parçayı kütüphaneden seçip siparişe bağla.", "{0} holds {1} parts; a drawing from the ERP must hold exactly one. Choose the part from the library and link it to the order.", "{0} enthält {1} Teile; eine Zeichnung aus dem ERP muss genau eines enthalten. Wählen Sie das Teil aus der Bibliothek und verknüpfen Sie es mit dem Auftrag.";
    ErpMap: "{0} için malzeme ve kalınlık yaz veya plaka olmadığını işaretle.", "Enter the material and thickness of {0}, or mark it as not a sheet.", "Geben Sie Material und Dicke von {0} an oder kennzeichnen Sie es als keine Platte.";
    ErpKind: "{0} bağlantısının türü değiştirilemez. Yeni bir bağlantı ekle.", "The type of {0} cannot be changed. Add a new connection.", "Die Art von {0} lässt sich nicht ändern. Fügen Sie eine neue Verbindung hinzu.";
    ErpSent: "{0} bildirimi şu an gönderiliyor veya zaten işlendi.", "The report for {0} is being sent or is already done.", "Die Meldung zu {0} wird gerade gesendet oder ist schon erledigt.";
    ErpOwns: "Bu kayıt {0} bağlantısından geliyor; değişikliği ERP'de yap. Burada not ekleyebilir ve siparişi kapatabilirsin.", "This record comes from {0}; change it in the ERP. Here you can add notes and close the order.", "Dieser Datensatz stammt aus {0}; ändern Sie ihn im ERP. Hier können Sie Notizen ergänzen und den Auftrag schließen.";
    ErpColumn: "Tabloda zorunlu sütun yok: {0}.", "The table lacks a required column: {0}.", "In der Tabelle fehlt eine Pflichtspalte: {0}.";
    ErpCell: "Tabloda {0}. satırın {1} hücresi okunamadı: {2}", "Row {0} of the table: the {1} cell could not be read: {2}", "Zeile {0} der Tabelle: Die Zelle {1} konnte nicht gelesen werden: {2}";
    ErpKey: "API anahtarı yok veya geçersiz. Anahtar, ERP sayfasında üretilir ve Authorization: Bearer başlığıyla gönderilir.", "The API key is missing or not valid. Create it on the ERP page and send it as Authorization: Bearer.", "Der API-Schlüssel fehlt oder ist ungültig. Erzeugen Sie ihn auf der Seite ERP und senden Sie ihn als Authorization: Bearer.";
    ErpLocal: "{0} yalnız bu bilgisayardan açık. Ağdaki başka bilgisayarlara ERP sayfasından izin verilir.", "{0} is open only to this computer. Allow other computers on the ERP page.", "{0} ist nur für diesen Rechner offen. Andere Rechner erlauben Sie auf der Seite ERP.";
    CamNone: "Bu işte takım yolu yok: testere, makas ve çubuk kesiminde kesim planını kullan.", "This job has no toolpath: for saw, shear and bar cutting use the cutting plan.", "Dieses Projekt hat keinen Schneidweg: Beim Sägen, Scheren und Stangenschneiden dient der Schnittplan.";
    CamFirst: "{0} bu makine türüyle ilk kez kullanılıyor. Önce çıktı penceresindeki uyarıyı onayla.", "{0} is being used with this machine type for the first time. Confirm the warning in the output window first.", "{0} wird mit dieser Maschinenart zum ersten Mal verwendet. Bestätigen Sie zuerst die Warnung im Ausgabefenster.";
    CamFault: "{0} post'unun yazdığı kod takım yoluyla aynı değil (satır {1}, {2}: {3}). Dosya verilmedi.", "The code written by the post {0} does not match the toolpath (line {1}, {2}: {3}). No file was written.", "Der vom Postprozessor {0} geschriebene Code stimmt nicht mit dem Schneidweg überein (Zeile {1}, {2}: {3}). Es wurde keine Datei geschrieben.";
    CamGouge: "Plaka {0}: {2} mm kerf ile kesim yolu bir parçanın içine giriyor ({1}). Parça boşluğunu en az kerf kadar yap ya da kerf değerini düzelt.", "Sheet {0}: with a {2} mm kerf the path cuts into a part ({1}). Make the part gap at least as wide as the kerf, or correct the kerf.", "Platte {0}: Bei {2} mm Schnittfuge schneidet der Weg in ein Teil ({1}). Machen Sie den Teileabstand mindestens so breit wie die Schnittfuge oder berichtigen Sie deren Wert.";
    CamMissed: "Plaka {0}: {1} parçasının bir kenarı kesilemiyor. Yol görünümünde işaretli yere bak; kerf veya takım çapı fazla büyük olabilir.", "Sheet {0}: an edge of part {1} cannot be cut. See the marked place in the path view; the kerf or tool may be too large.", "Platte {0}: Eine Kante von Teil {1} kann nicht geschnitten werden. Sehen Sie sich die markierte Stelle in der Wegansicht an; Schnittfuge oder Werkzeug sind vielleicht zu groß.";
    CamOrder: "Plaka {0}: {1} parçası içi bitmeden serbest kalıyor. Bu çizimi destek için bize bildir.", "Sheet {0}: part {1} would come loose before its inside is finished. Please report this drawing.", "Platte {0}: Teil {1} löst sich, bevor sein Inneres fertig ist. Bitte melden Sie uns diese Zeichnung.";
    CamPlate: "Plaka {0}: kesim yolu plakanın veya kusursuz bölgenin dışına çıkıyor ({1}). Kenar payını veya giriş boyunu değiştir.", "Sheet {0}: the path leaves the sheet or enters a defect ({1}). Change the edge margin or the lead-in length.", "Platte {0}: Der Weg verlässt die Platte oder läuft in eine Fehlstelle ({1}). Ändern Sie den Randabstand oder die Anschnittlänge.";
    CamMachine: "Plaka {0} makinenin kesim alanından büyük. Alanı Ayarlar > Kesim yolu ve G-kodu sayfasında denetle veya daha küçük plaka seç.", "Sheet {0} is larger than the machine's cutting area. Check the area under Settings > Toolpath and G-code or use a smaller sheet.", "Platte {0} ist größer als der Arbeitsbereich der Maschine. Prüfen Sie den Bereich unter Einstellungen > Schneidweg und G-Code oder verwenden Sie eine kleinere Platte.";
    CamSpeed: "Kesim veya markalama hızı yazılmamış. Ayarlar > Makine ve süre sayfasında bu malzemenin hızını yaz.", "The cutting or marking speed is missing. Enter it for this material under Settings > Machine and time.", "Die Schnitt- oder Markiergeschwindigkeit fehlt. Tragen Sie sie für dieses Material unter Einstellungen > Maschine und Zeit ein.";
    CamTool: "Kerf veya takım çapı sıfır; bütün parçalar küçük çıkardı. Ayarlar > Kesim yolu ve G-kodu sayfasında değeri yaz.", "The kerf or tool diameter is zero, so every part would come out too small. Enter it under Settings > Toolpath and G-code.", "Schnittfuge oder Werkzeugdurchmesser ist null; alle Teile würden zu klein. Tragen Sie den Wert unter Einstellungen > Schneidweg und G-Code ein.";
    CutTable: "Kesim tablosu okunamadı ({0}). SheetCam (.tools), Fusion (.json) veya QtPlasmaC (_material.cfg) dosyası seç.", "The cutting table could not be read ({0}). Choose a SheetCam (.tools), Fusion (.json) or QtPlasmaC (_material.cfg) file.", "Die Schneidtabelle konnte nicht gelesen werden ({0}). Wählen Sie eine Datei aus SheetCam (.tools), Fusion (.json) oder QtPlasmaC (_material.cfg).";
    TooLargePage: "1:1 PDF en çok 5080 mm olabilir; bu plaka daha büyük. DXF kullan.", "A 1:1 PDF can be at most 5080 mm; this sheet is larger. Use DXF instead.", "Eine PDF 1:1 kann höchstens 5080 mm groß sein; diese Platte ist größer. Verwenden Sie DXF.";
}

#[derive(Debug)]
pub struct Fail {
    pub code: Code,
    args: Vec<String>,
}

impl Fail {
    pub fn text(&self, language: &str) -> String {
        let template = self.code.text(Lang::new(language)).to_owned();
        self.args.iter().enumerate().fold(template, |t, (i, a)| t.replace(&format!("{{{i}}}"), a))
    }
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text("tr"))
    }
}

impl std::error::Error for Fail {}

/// Bir iletinin istenen dildeki yazısı.
pub fn text(code: Code, args: &[&dyn fmt::Display], language: &str) -> String {
    Fail { code, args: args.iter().map(ToString::to_string).collect() }.text(language)
}

pub fn fail(code: Code, args: &[&dyn fmt::Display]) -> anyhow::Error {
    Fail { code, args: args.iter().map(ToString::to_string).collect() }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Çeviride kaybolan `{0}` kullanıcıya eksik ileti gösterir.
    #[test]
    fn every_language_uses_the_same_values() {
        let slots = |s: &str| (0..5).filter(|i| s.contains(&format!("{{{i}}}"))).collect::<Vec<_>>();
        for c in ALL {
            let wanted = slots(c.text(Lang::Tr));
            for lang in [Lang::En, Lang::De] {
                assert_eq!(slots(c.text(lang)), wanted, "{c:?} {lang:?}");
            }
        }
    }
}
