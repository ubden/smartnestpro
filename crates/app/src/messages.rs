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
    SheetLocked: "Bu plaka kesildi; değişmez. Önce kesimi geri al.", "This sheet has been cut and cannot change. Undo the cut first.", "Diese Platte ist geschnitten und lässt sich nicht ändern. Nehmen Sie zuerst den Schnitt zurück.";
    LabelField: "Etikette tanınmayan alan: {0}. Kodda yalnız kimlik alanları kullanılabilir ({kimlik}, {no}, {siparis}, {plaka}).", "Unknown label field: {0}. Codes may only hold identity fields ({id}, {code}, {order}, {sheet}).", "Unbekanntes Etikettenfeld: {0}. Codes dürfen nur Kennungsfelder enthalten ({id}, {nummer}, {auftrag}, {platte}).";
    LabelCode: "Kod yazılamadı: {0}", "The code could not be written: {0}", "Der Code konnte nicht geschrieben werden: {0}";
    LabelCount: "Basılacak etiket yok veya çok fazla ({0}); bir seferde en çok 5000 etiket basılır.", "There are no labels to print, or too many ({0}); at most 5000 can be printed at once.", "Es gibt keine Etiketten zu drucken oder zu viele ({0}); auf einmal sind höchstens 5000 möglich.";
    TitleFields: "{0} resminin antetinde {1} zorunlu alan boş. Çıktı penceresinde veya Teknik resim ekranında doldur.", "The title block of {0} has {1} empty required fields. Fill them in the Output window or on the Drawing screen.", "Im Schriftfeld von {0} sind {1} Pflichtfelder leer. Füllen Sie sie im Fenster Ausgabe oder in der Ansicht Technische Zeichnung aus.";
    PostMissing: "{0} post'u bulunamadı. Ayarlar > Kesim yolu ve G-kodu sayfasından bir post seç.", "The post {0} was not found. Choose a post under Settings > Toolpath and G-code.", "Der Postprozessor {0} wurde nicht gefunden. Wählen Sie unter Einstellungen > Schneidweg und G-Code einen aus.";
    PostFailed: "{0} post'u çalışmadı: {1}", "The post {0} failed: {1}", "Der Postprozessor {0} ist fehlgeschlagen: {1}";
    PostUnfit: "{0} post'u bu makine türünü desteklemiyor. Ayarlar > Kesim yolu ve G-kodu sayfasından başka bir post seç.", "The post {0} does not support this machine type. Choose another under Settings > Toolpath and G-code.", "Der Postprozessor {0} unterstützt diese Maschinenart nicht. Wählen Sie unter Einstellungen > Schneidweg und G-Code einen anderen.";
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
