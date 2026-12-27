//! Kullanıcıya giden hata iletileri: ne oldu, neden, ne yapmalı. Her ileti iki dilde
//! yazılmadan derlenmez.
use std::fmt;

macro_rules! messages {
    ($($code:ident: $tr:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Code { $($code),* }
        impl Code {
            fn text(self, turkish: bool) -> &'static str {
                match self { $(Self::$code => if turkish { $tr } else { $en }),* }
            }
        }
    };
}

messages! {
    NoPlate: "Plaka yok. Sağdaki Plaka bölümünden en az bir plaka ekle.", "There is no sheet. Add at least one in the Sheets section on the right.";
    NoParts: "Yerleştirilecek parça yok. Bir DXF veya SVG dosyası bırak.", "There are no parts to nest. Drop a DXF or SVG file.";
    NothingFits: "Hiçbir parça plakaya sığmıyor. Plaka ölçüsünü, kenar payını veya dönüş iznini değiştir.", "No part fits on the sheet. Change the sheet size, the edge margin or the allowed rotation.";
    TooMany: "Bir işte en çok 10.000 parça yerleştirilebilir; şu an {0}. Adetleri azalt veya işi böl.", "A job can hold at most 10,000 parts; this one has {0}. Lower the quantities or split the job.";
    SaveFailed: "Kaydedilemedi: {0}. Klasöre yazma iznin olduğundan ve diskte yer bulunduğundan emin ol.", "Could not save {0}. Check that you can write to the folder and that the disk has space.";
    OpenFailed: "Açılamadı: {0}. Dosya bozuk veya SmartNestPro projesi değil.", "Could not open {0}. The file is damaged or is not a SmartNestPro project.";
    Newer: "Bu proje SmartNestPro'nun daha yeni bir sürümüyle kaydedilmiş. Uygulamayı güncelleyip yeniden aç.", "This project was saved by a newer version of SmartNestPro. Update the app and open it again.";
    FileMissing: "Dosya okunamadı: {0}. Taşınmış, silinmiş veya başka bir program tarafından kilitlenmiş olabilir.", "Could not read {0}. It may have been moved, deleted or locked by another program.";
    FileTooBig: "{0} çok büyük ({1} MB); sınır 300 MB. Çizimi parçalara bölüp yeniden dene.", "{0} is too large ({1} MB); the limit is 300 MB. Split the drawing and try again.";
    FileSlow: "Dosya 90 saniyede okunamadı. Kullanılmayan blokları ve yazıları temizleyip yeniden dene.", "The file could not be read within 90 seconds. Remove unused blocks and text and try again.";
    FileBroken: "Dosya okunurken okuma süreci kapandı; dosya bozuk olabilir. Çizim programında açıp yeniden kaydetmeyi dene.", "The reader stopped while reading this file; it may be damaged. Try opening and saving it again in your CAD program.";
    FileUnread: "Dosya okunamadı ({0}). DXF veya SVG olarak yeniden kaydetmeyi dene.", "The file could not be read ({0}). Try saving it again as DXF or SVG.";
    AiNotPdf: "Bu Illustrator dosyası PDF uyumlu kaydedilmemiş. Illustrator'da 'PDF Uyumlu Dosya Oluştur' seçeneğiyle veya SVG ya da DXF olarak yeniden kaydet.", "This Illustrator file was saved without PDF compatibility. Save it again with 'Create PDF Compatible File' turned on, or as SVG or DXF.";
    PdfLocked: "PDF parola korumalı. Parolasını kaldırıp yeniden dene.", "The PDF is password protected. Remove the password and try again.";
    PdfNoVector: "PDF'te çizgi yok; taranmış resim veya yalnız yazı olabilir. Çizimi DXF olarak iste.", "The PDF has no lines; it may be a scan or text only. Ask for the drawing as DXF.";
    TableEmpty: "{0} içinde okunacak satır yok.", "There are no rows to read in {0}.";
    TableBroken: "Liste okunamadı: {0}. Dosya bozuk veya parola korumalı olabilir. Excel'de XLSX veya CSV olarak yeniden kaydet.", "Could not read the list {0}. It may be damaged or password protected. Save it again as XLSX or CSV.";
    NoResult: "Henüz yerleşim yok. Önce Yerleştir'e bas.", "There is no nesting yet. Press Nest first.";
    Stale: "Yerleşim eski: parçalar, plakalar veya ayarlar sonradan değişti. Yeniden yerleştir.", "The nesting is out of date: parts, sheets or settings changed after it was made. Nest again.";
    Invalid: "Yerleşim son denetimden geçmedi, bu yüzden dışa aktarılmadı ({0}). Yeniden yerleştir.", "The nesting did not pass the final check, so it was not exported ({0}). Nest again.";
    NotFound: "Bu öğe projede artık yok.", "This item is no longer in the project.";
    BadNumber: "Geçersiz değer: {0}.", "Invalid value: {0}.";
    EngineFailed: "Yerleşim motoru hata verdi: {0}", "The nesting engine failed: {0}";
    NoTime: "Bu sürede yerleşim bulunamadı. Süreyi uzatıp yeniden dene.", "No nesting was found in this time. Allow more time and try again.";
    AllReleased: "Bütün parçalar yayımlanmış plakalarda. Yeni parça ekle veya adedi artır.", "Every part is on a released sheet. Add parts or raise a quantity.";
    PinsClash: "Sabit parçalar şimdiki boşluk veya kenar payına uymuyor. Sabitlemeyi kaldır ya da boşluğu eski değerine getir.", "The pinned parts do not meet the current gap or edge margin. Unpin them or restore the old gap.";
    NoFold: "{0} bu kenardan açılamıyor: kat kenarı tek parça düz bir çizgi olmalı.", "{0} cannot be unfolded along this side: the fold edge must be one straight line.";
    NotBox: "{0} dikdörtgen değil; kenar bandı düşümü ve işleme payı yalnız dikdörtgen parçada hesaplanır.", "{0} is not a rectangle; edge band deduction and machining allowance only work on rectangles.";
    TooThin: "{0} için yazılan pay parçadan büyük.", "The allowance entered for {0} is larger than the part.";
    MoveBreaks: "Bu değişiklik yapılamıyor: {0}.", "This change is not possible: {0}.";
    BadFactor: "Ölçülen süre hesaplananla (yaklaşık {0} dk) bağdaşmıyor. Dakika yazdığından ve bütün plakaların toplamını verdiğinden emin ol.", "The measured time does not fit the calculated one (about {0} min). Enter minutes, for all sheets together.";
    NoRoom: "Parça buraya sığmıyor ve yakınında boş yer yok.", "The part does not fit here and there is no free space nearby.";
    TurnForbidden: "Bu parçanın dönüş kuralı bu açıya izin vermiyor. Sağdaki Dönüş ayarını değiştir.", "This part's rotation rule does not allow that angle. Change the Rotation setting on the right.";
    NoStock: "{0} plakasından boşta kalmadı: stoktakilerin hepsi ayrılmış veya kesilmiş. Başka plaka seç ya da stoğu düzelt.", "No free {0} sheets are left: all are reserved or cut. Choose another sheet or correct the stock.";
    RemnantUsed: "Bu kesim geri alınamıyor: oluşan {0} artığı başka işte kullanılmış veya silinmiş.", "This cut cannot be undone: its remnant {0} has been used in another job or deleted.";
    InUse: "{0} silinemiyor: {1} kayıt bunu kullanıyor.", "{0} cannot be deleted: {1} records use it.";
    NameNeeded: "Ad boş olamaz.", "The name cannot be empty.";
    Taken: "{0} zaten kayıtlı. Başka bir numara yaz.", "{0} already exists. Use another number.";
    ProgramMissing: "{0} programı bu bilgisayarın atölye kaydında yok; başka bilgisayarda yayımlanmış veya Stok sayfasından bırakılmış. Yayımı geri alıp yeniden yayımla.", "Program {0} is not in this computer's shop records; it was released on another computer or freed on the Stock page. Undo the release and release it again.";
    SheetLocked: "Bu plaka kesildi; değişmez. Önce kesimi geri al.", "This sheet has been cut and cannot change. Undo the cut first.";
    LabelField: "Etikette tanınmayan alan: {0}. Kodda yalnız kimlik alanları kullanılabilir ({kimlik}, {no}, {siparis}, {plaka}).", "Unknown label field: {0}. Codes may only hold identity fields ({id}, {code}, {order}, {sheet}).";
    LabelCode: "Kod yazılamadı: {0}", "The code could not be written: {0}";
    LabelCount: "Basılacak etiket yok veya çok fazla ({0}); bir seferde en çok 5000 etiket basılır.", "There are no labels to print, or too many ({0}); at most 5000 can be printed at once.";
    TitleFields: "{0} resminin antetinde {1} zorunlu alan boş. Çıktı penceresinde veya Teknik resim ekranında doldur.", "The title block of {0} has {1} empty required fields. Fill them in the Output window or on the Drawing screen.";
    PostMissing: "{0} post'u bulunamadı. Ayarlar > Kesim yolu ve G-kodu sayfasından bir post seç.", "The post {0} was not found. Choose a post under Settings > Toolpath and G-code.";
    PostFailed: "{0} post'u çalışmadı: {1}", "The post {0} failed: {1}";
    PostUnfit: "{0} post'u bu makine türünü desteklemiyor. Ayarlar > Kesim yolu ve G-kodu sayfasından başka bir post seç.", "The post {0} does not support this machine type. Choose another under Settings > Toolpath and G-code.";
    CamNone: "Bu işte takım yolu yok: testere, makas ve çubuk kesiminde kesim planını kullan.", "This job has no toolpath: for saw, shear and bar cutting use the cutting plan.";
    CamFirst: "{0} bu makine türüyle ilk kez kullanılıyor. Önce çıktı penceresindeki uyarıyı onayla.", "{0} is being used with this machine type for the first time. Confirm the warning in the output window first.";
    CamFault: "{0} post'unun yazdığı kod takım yoluyla aynı değil (satır {1}, {2}: {3}). Dosya verilmedi.", "The code written by the post {0} does not match the toolpath (line {1}, {2}: {3}). No file was written.";
    CamGouge: "Plaka {0}: {2} mm kerf ile kesim yolu bir parçanın içine giriyor ({1}). Parça boşluğunu en az kerf kadar yap ya da kerf değerini düzelt.", "Sheet {0}: with a {2} mm kerf the path cuts into a part ({1}). Make the part gap at least as wide as the kerf, or correct the kerf.";
    CamMissed: "Plaka {0}: {1} parçasının bir kenarı kesilemiyor. Yol görünümünde işaretli yere bak; kerf veya takım çapı fazla büyük olabilir.", "Sheet {0}: an edge of part {1} cannot be cut. See the marked place in the path view; the kerf or tool may be too large.";
    CamOrder: "Plaka {0}: {1} parçası içi bitmeden serbest kalıyor. Bu çizimi destek için bize bildir.", "Sheet {0}: part {1} would come loose before its inside is finished. Please report this drawing.";
    CamPlate: "Plaka {0}: kesim yolu plakanın veya kusursuz bölgenin dışına çıkıyor ({1}). Kenar payını veya giriş boyunu değiştir.", "Sheet {0}: the path leaves the sheet or enters a defect ({1}). Change the edge margin or the lead-in length.";
    CamMachine: "Plaka {0} makinenin kesim alanından büyük. Alanı Ayarlar > Kesim yolu ve G-kodu sayfasında denetle veya daha küçük plaka seç.", "Sheet {0} is larger than the machine's cutting area. Check the area under Settings > Toolpath and G-code or use a smaller sheet.";
    CamSpeed: "Kesim veya markalama hızı yazılmamış. Ayarlar > Makine ve süre sayfasında bu malzemenin hızını yaz.", "The cutting or marking speed is missing. Enter it for this material under Settings > Machine and time.";
    CamTool: "Kerf veya takım çapı sıfır; bütün parçalar küçük çıkardı. Ayarlar > Kesim yolu ve G-kodu sayfasında değeri yaz.", "The kerf or tool diameter is zero, so every part would come out too small. Enter it under Settings > Toolpath and G-code.";
    CutTable: "Kesim tablosu okunamadı ({0}). SheetCam (.tools), Fusion (.json) veya QtPlasmaC (_material.cfg) dosyası seç.", "The cutting table could not be read ({0}). Choose a SheetCam (.tools), Fusion (.json) or QtPlasmaC (_material.cfg) file.";
    TooLargePage: "1:1 PDF en çok 5080 mm olabilir; bu plaka daha büyük. DXF kullan.", "A 1:1 PDF can be at most 5080 mm; this sheet is larger. Use DXF instead.";
}

#[derive(Debug)]
pub struct Fail {
    pub code: Code,
    args: Vec<String>,
}

impl Fail {
    pub fn text(&self, language: &str) -> String {
        let template = self.code.text(language != "en").to_owned();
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
