import * as atolye from "./texts/atolye";
import * as baglanti from "./texts/baglanti";
import * as belge from "./texts/belge";
import * as cam from "./texts/cam";
import * as giris from "./texts/giris";
import * as hakkinda from "./texts/hakkinda";
import * as erp from "./texts/erp";
import * as izle from "./texts/izle";
import * as pano from "./texts/pano";
import * as sektor from "./texts/sektor";
import type { Language, Settings } from "./types";

const tr = {
  ...atolye.tr, ...baglanti.tr, ...belge.tr, ...cam.tr, ...erp.tr, ...giris.tr, ...hakkinda.tr, ...izle.tr, ...pano.tr, ...sektor.tr,
  parts: "Parçalar", sheets: "Plakalar", sheet: "Plaka", layout: "Yerleşim", addFiles: "Dosya ekle", nest: "Yerleştir", nestMore: "Aramayı sürdür",
  stop: "Durdur", export: "Dışa aktar", save: "Kaydet", saveAs: "Farklı kaydet", open: "Proje aç", newProject: "Yeni proje", undo: "Geri al", redo: "Yinele",
  settings: "Ayarlar", company: "Firma bilgisi", commands: "Komutlar", search: "Komut ara", noCommand: "Eşleşen komut yok", untitled: "Adsız proje",
  dropTitle: "Çizimleri buraya bırak", dropText: "DXF, DWG, SVG, PDF, AI, LightBurn veya Excel listesi; tek dosya, çok dosya ya da klasör.", choose: "Dosya seç", trySample: "Örnek işle dene",
  recent: "Son projeler", dropNow: "Bırakınca eklenecek", reading: "Dosyalar okunuyor…", unread: "Okunamayan dosyalar",
  checkSizes: "Ölçüler doğru mu?", checkSizesText: "Yanlış birim malzeme ziyan eder. Her çizimin gerçek ölçüsüne bir bak.",
  sizesOk: "Ölçüler doğru, yerleştir", sizesOkOnly: "Yalnız onayla", unitFile: "Birim dosyada yazıyor", unitHint: "Birim ipucundan tahmin edildi", unitAssumed: "Birim belirsiz, mm varsayıldı",
  scale: "Ölçek", layers: "Katmanlar", object: "nesne", repairs: "Onarımlar", noRepairs: "Onarım gerekmedi.", warnings: "Uyarılar", back: "Geri",
  cut: "Kes", mark: "Markala", bend: "Bük", ignore: "Yok say", before: "Dosyadaki hâli", after: "Onarılmış hâli", details: "İncele", remove: "Kaldır",
  duplicate: "Üst üste çizilmiş kopya silindi", gap: "Boşluk kapatıldı", bridge: "Tutma köprüsü, çıktıda açık kalır", ask: "Boşluk var, kapatılsın mı?", openLine: "Açık kalan çizgi",
  undoFix: "Geri al", redoFix: "Yeniden uygula", closeGap: "Kapat",
  piece: "parça", copies: "adet", quantity: "Adet", name: "Ad", size: "Ölçü", hole: "delik", holes: "delik", bridges: "köprü", selected: "seçili",
  noParts: "Bu çizimde kapalı kesim çizgisi bulunamadı.", exception: "Bu parçaya özel", useDefault: "Varsayılana dön", blockedTag: "sığmıyor",
  rotation: "Dönüş", free: "Serbest", quarter: "90°", grain: "Damar (0/180°)", fixed: "Sabit", list: "Açı listesi", mirror: "Aynalanabilir",
  gapLabel: "Parça arası", edgeLabel: "Kenar payı", secondsLabel: "Süre", secondsUnit: "sn", partDefault: "Parça varsayılanı",
  repeatable: "Her seferinde aynı sonuç", 
  width: "En", height: "Boy", stock: "Stok", addPlate: "Plaka ekle", turnPlate: "Plakayı çevir",
  utilization: "Verim", used: "Kullanılan", placed: "Yerleşen", 
  searching: "Aranıyor", searchTitle: "Arama", full: "dolu", restOf: "kalan", drawing: "Çizim ayrıntısı", drawingText: "Katman, ölçü ve onarımları buradan değiştirebilirsin.", ready: "Tamam", 
  blockedOne: "{0} hiçbir plakaya sığmıyor: en az {1} × {2} gerekir.", blockedTurn: "Plaka çevrilirse sığar.", blockedMany: "{0} parça sığmıyor", unplaced: "Yerleşmeyenler",
  stale: "Yerleşim eski. Parça, plaka veya ayar sonradan değişti.", staleShort: "eski", staleTitle: "Yerleşim güncel değil", unconfirmed: "Ölçü onayı bekliyor",
  fit: "Sığdır", zoomIn: "Yakınlaştır", zoomOut: "Uzaklaştır", all: "Tümü",
  format: "Biçim", 
  polyline: "Eğrileri çoklu çizgiye çevir", polylineText: "Spline okuyamayan makineler için; sapma 0,01 mm.", outline: "Plaka kenarını ekle",
  preview: "Önizleme", number: "Belge no", material: "Malzeme", exported: "Kaydedildi: {0}", staleExport: "Bu yerleşim eski ayarlarla yapıldı. Yine de dışa aktarılsın mı?", exportAnyway: "Yine de aktar",
  paper: "Kâğıt", cancel: "Vazgeç", close: "Kapat", saved: "Kaydedildi", dontSave: "Kaydetme", unsavedTitle: "Değişiklikler kaydedilsin mi?", unsavedText: "Kaydetmezsen bu projedeki son değişiklikler kaybolur.",
  recoverTitle: "Kaydedilmemiş iş bulundu", recoverText: "Uygulama son seferinde beklenmedik biçimde kapanmış. Kaldığın yerden sürdürebilirsin.", recover: "İşi geri getir", discard: "Sil",
  language: "Dil", unit: "Ölçü birimi", inch: "inç", currency: "Para birimi", theme: "Tema", system: "Sistem", light: "Açık", dark: "Koyu",
  welcome: "Hoş geldin", welcomeText: "Üç kısa adım; hepsini sonradan değiştirebilirsin.", sectorTitle: "Ne kesiyorsun?", machineTitle: "Hangi makineyle?", presetNote: "Boşluk ve plaka ölçüleri başlangıç değeridir; kendi makinene göre düzelt.",
  next: "Devam", finish: "Başla",
  companyTitle: "Föylerde görünecek bilgiler", companyText: "Yalnız senin oluşturduğun belgelerin antedinde görünür. Boş bırakabilirsin.",
  companyName: "Firma adı", address: "Adres", phone: "Telefon", email: "E-posta", taxOffice: "Vergi dairesi", taxNo: "Vergi no", drawnBy: "Çizen", approvedBy: "Onaylayan",
  defaultsText: "Yeni projeler bu değerlerle başlar.", saveDefaults: "Şu anki plaka ve boşlukları varsayılan yap", general: "Genel", engines: "Motorlar",
  badNumber: "Geçersiz sayı", selectAll: "Tümünü seç", deletePart: "Parçayı sil", showParts: "Parçaları göster", showLayout: "Yerleşimi göster", project: "Proje",
  w_recovered: "Dosya hasarlıydı, okunabilen kısmı alındı: {0}", w_model_space_guessed: "Model alanı işaretli değildi, tahmin edildi.", w_count_mismatch: "Dosyadaki bazı nesneler okunamadı: {0}", w_zero_length: "{0} nesnenin boyu sıfır, atlandı.",
  w_bad_numbers: "{0} nesnede geçersiz koordinat var, atlandı.", w_svg_clip: "Kırpma maskesi uygulanmadı, çizim tam alındı.", w_open_cuts: "{0} açık kesim çizgisi hiçbir parçanın içinde değil; yerleştirilmeyecek.", w_inner_cuts: "{0} açık kesim çizgisi parçanın içinde; onunla birlikte taşınır.",
  w_loose_marks: "{0} markalama çizgisi hiçbir parçanın içinde değil; yerleştirilmeyecek.", w_self_crossing: "{0} dış hat kendini kesiyor; yerleştirilmeyecek.", w_skipped: "Geometriye çevrilmedi: {0}",
};

export type Text = keyof typeof tr;

const en: Record<Text, string> = {
  ...atolye.en, ...baglanti.en, ...belge.en, ...cam.en, ...erp.en, ...giris.en, ...hakkinda.en, ...izle.en, ...pano.en, ...sektor.en,
  parts: "Parts", sheets: "Sheets", sheet: "Sheet", layout: "Nesting", addFiles: "Add files", nest: "Nest", nestMore: "Keep searching",
  stop: "Stop", export: "Export", save: "Save", saveAs: "Save as", open: "Open project", newProject: "New project", undo: "Undo", redo: "Redo",
  settings: "Settings", company: "Company details", commands: "Commands", search: "Search commands", noCommand: "No matching command", untitled: "Untitled project",
  dropTitle: "Drop drawings here", dropText: "DXF, DWG, SVG, PDF, AI, LightBurn or an Excel list: one file, many files or a folder.", choose: "Choose files", trySample: "Try a sample job",
  recent: "Recent projects", dropNow: "Release to add", reading: "Reading files…", unread: "Files that could not be read",
  checkSizes: "Are the sizes right?", checkSizesText: "A wrong unit wastes material. Check the real size of each drawing.",
  sizesOk: "Sizes are right, nest", sizesOkOnly: "Confirm only", unitFile: "Unit is stated in the file", unitHint: "Unit guessed from a hint", unitAssumed: "Unit unknown, mm assumed",
  scale: "Scale", layers: "Layers", object: "objects", repairs: "Repairs", noRepairs: "No repairs were needed.", warnings: "Warnings", back: "Back",
  cut: "Cut", mark: "Mark", bend: "Bend", ignore: "Ignore", before: "As in the file", after: "Repaired", details: "Inspect", remove: "Remove",
  duplicate: "Overlapping duplicate removed", gap: "Gap closed", bridge: "Holding bridge, stays open in the output", ask: "There is a gap. Close it?", openLine: "Line left open",
  undoFix: "Undo", redoFix: "Apply again", closeGap: "Close",
  piece: "parts", copies: "pcs", quantity: "Quantity", name: "Name", size: "Size", hole: "hole", holes: "holes", bridges: "bridges", selected: "selected",
  noParts: "No closed cutting line was found in this drawing.", exception: "Only for this part", useDefault: "Back to default", blockedTag: "does not fit",
  rotation: "Rotation", free: "Free", quarter: "90°", grain: "Grain (0/180°)", fixed: "Fixed", list: "Angle list", mirror: "May be mirrored",
  gapLabel: "Between parts", edgeLabel: "Edge margin", secondsLabel: "Time", secondsUnit: "s", partDefault: "Part default",
  repeatable: "Same result every time", 
  width: "Width", height: "Height", stock: "Stock", addPlate: "Add sheet", turnPlate: "Turn the sheet",
  utilization: "Utilisation", used: "Used", placed: "Placed", 
  searching: "Searching", searchTitle: "Search", full: "filled", restOf: "left over", drawing: "Drawing details", drawingText: "Change layers, size and repairs here.", ready: "Done", 
  blockedOne: "{0} does not fit on any sheet: it needs at least {1} × {2}.", blockedTurn: "It fits if the sheet is turned.", blockedMany: "{0} parts do not fit", unplaced: "Not placed",
  stale: "This nesting is out of date. A part, sheet or setting changed after it was made.", staleShort: "out of date", staleTitle: "This nesting is out of date", unconfirmed: "Size not confirmed",
  fit: "Fit", zoomIn: "Zoom in", zoomOut: "Zoom out", all: "All",
  format: "Format", 
  polyline: "Convert curves to polylines", polylineText: "For machines that cannot read splines; deviation 0.01 mm.", outline: "Include the sheet outline",
  preview: "Preview", number: "Document no.", material: "Material", exported: "Saved: {0}", staleExport: "This nesting was made with older settings. Export it anyway?", exportAnyway: "Export anyway",
  paper: "Paper", cancel: "Cancel", close: "Close", saved: "Saved", dontSave: "Don't save", unsavedTitle: "Save the changes?", unsavedText: "If you don't save, the latest changes to this project are lost.",
  recoverTitle: "Unsaved work was found", recoverText: "The app closed unexpectedly last time. You can continue where you left off.", recover: "Restore the work", discard: "Delete",
  language: "Language", unit: "Unit", inch: "inch", currency: "Currency", theme: "Theme", system: "System", light: "Light", dark: "Dark",
  welcome: "Welcome", welcomeText: "Three short steps; you can change everything later.", sectorTitle: "What do you cut?", machineTitle: "With which machine?", presetNote: "Spacing and sheet sizes are starting values; adjust them to your machine.",
  next: "Next", finish: "Start",
  companyTitle: "Details shown on printed sheets", companyText: "Appears only in the title blocks of documents you create. You can leave it empty.",
  companyName: "Company name", address: "Address", phone: "Phone", email: "Email", taxOffice: "Tax office", taxNo: "Tax no.", drawnBy: "Drawn by", approvedBy: "Approved by",
  defaultsText: "New projects start with these values.", saveDefaults: "Make the current sheets and spacing the default", general: "General", engines: "Engines",
  badNumber: "Invalid number", selectAll: "Select all", deletePart: "Delete part", showParts: "Show parts", showLayout: "Show nesting", project: "Project",
  w_recovered: "The file was damaged; the readable part was loaded: {0}", w_model_space_guessed: "Model space was not marked and had to be guessed.", w_count_mismatch: "Some objects in the file could not be read: {0}", w_zero_length: "{0} zero-length objects were skipped.",
  w_bad_numbers: "{0} objects with invalid coordinates were skipped.", w_svg_clip: "The clipping mask was not applied; the whole drawing was loaded.", w_open_cuts: "{0} open cutting lines are not inside any part and will not be nested.", w_inner_cuts: "{0} open cutting lines are inside a part and move with it.",
  w_loose_marks: "{0} marking lines are not inside any part and will not be nested.", w_self_crossing: "{0} outlines cross themselves and will not be nested.", w_skipped: "Not converted to geometry: {0}",
};

const de: Record<Text, string> = {
  ...atolye.de, ...baglanti.de, ...belge.de, ...cam.de, ...erp.de, ...giris.de, ...hakkinda.de, ...izle.de, ...pano.de, ...sektor.de,
  parts: "Teile", sheets: "Platten", sheet: "Platte", layout: "Nesting", addFiles: "Dateien hinzufügen", nest: "Verschachteln", nestMore: "Weitersuchen",
  stop: "Anhalten", export: "Ausgeben", save: "Speichern", saveAs: "Speichern unter", open: "Projekt öffnen", newProject: "Neues Projekt", undo: "Rückgängig", redo: "Wiederholen",
  settings: "Einstellungen", company: "Firmendaten", commands: "Befehle", search: "Befehl suchen", noCommand: "Kein passender Befehl", untitled: "Unbenanntes Projekt",
  dropTitle: "Zeichnungen hier ablegen", dropText: "DXF, DWG, SVG, PDF, AI, LightBurn oder eine Excel-Liste: eine Datei, mehrere Dateien oder ein Ordner.", choose: "Dateien wählen", trySample: "Beispielauftrag ausprobieren",
  recent: "Letzte Projekte", dropNow: "Zum Hinzufügen loslassen", reading: "Dateien werden gelesen…", unread: "Nicht lesbare Dateien",
  checkSizes: "Stimmen die Maße?", checkSizesText: "Eine falsche Einheit kostet Material. Prüfen Sie das wirkliche Maß jeder Zeichnung.",
  sizesOk: "Maße stimmen, verschachteln", sizesOkOnly: "Nur bestätigen", unitFile: "Einheit steht in der Datei", unitHint: "Einheit aus einem Hinweis abgeleitet", unitAssumed: "Einheit unbekannt, mm angenommen",
  scale: "Maßstab", layers: "Layer", object: "Objekte", repairs: "Reparaturen", noRepairs: "Keine Reparatur nötig.", warnings: "Warnungen", back: "Zurück",
  cut: "Schneiden", mark: "Markieren", bend: "Biegen", ignore: "Ignorieren", before: "Wie in der Datei", after: "Repariert", details: "Ansehen", remove: "Entfernen",
  duplicate: "Übereinanderliegende Kopie entfernt", gap: "Lücke geschlossen", bridge: "Haltesteg, bleibt in der Ausgabe offen", ask: "Hier ist eine Lücke. Schließen?", openLine: "Offen gebliebene Linie",
  undoFix: "Rückgängig", redoFix: "Erneut anwenden", closeGap: "Schließen",
  piece: "Teile", copies: "Stück", quantity: "Stückzahl", name: "Name", size: "Maß", hole: "Loch", holes: "Löcher", bridges: "Stege", selected: "ausgewählt",
  noParts: "In dieser Zeichnung wurde keine geschlossene Schnittlinie gefunden.", exception: "Nur für dieses Teil", useDefault: "Zurück zur Vorgabe", blockedTag: "passt nicht",
  rotation: "Drehung", free: "Frei", quarter: "90°", grain: "Maserung (0/180°)", fixed: "Fest", list: "Winkelliste", mirror: "Spiegeln erlaubt",
  gapLabel: "Teileabstand", edgeLabel: "Randabstand", secondsLabel: "Zeit", secondsUnit: "s", partDefault: "Vorgabe für Teile",
  repeatable: "Jedes Mal dasselbe Ergebnis",
  width: "Breite", height: "Höhe", stock: "Lager", addPlate: "Platte hinzufügen", turnPlate: "Platte drehen",
  utilization: "Ausnutzung", used: "Verbraucht", placed: "Gelegt",
  searching: "Suche läuft", searchTitle: "Suche", full: "belegt", restOf: "Rest", drawing: "Zeichnungsdetails", drawingText: "Layer, Maß und Reparaturen können Sie hier ändern.", ready: "Fertig",
  blockedOne: "{0} passt auf keine Platte: nötig sind mindestens {1} × {2}.", blockedTurn: "Mit gedrehter Platte passt es.", blockedMany: "{0} Teile passen nicht", unplaced: "Nicht gelegt",
  stale: "Dieses Nesting ist veraltet. Ein Teil, eine Platte oder eine Einstellung wurde danach geändert.", staleShort: "veraltet", staleTitle: "Dieses Nesting ist veraltet", unconfirmed: "Maß nicht bestätigt",
  fit: "Einpassen", zoomIn: "Vergrößern", zoomOut: "Verkleinern", all: "Alle",
  format: "Format",
  polyline: "Kurven in Polylinien umwandeln", polylineText: "Für Maschinen, die keine Splines lesen; Abweichung 0,01 mm.", outline: "Plattenrand mit ausgeben",
  preview: "Vorschau", number: "Dokument-Nr.", material: "Material", exported: "Gespeichert: {0}", staleExport: "Dieses Nesting entstand mit älteren Einstellungen. Trotzdem ausgeben?", exportAnyway: "Trotzdem ausgeben",
  paper: "Papier", cancel: "Abbrechen", close: "Schließen", saved: "Gespeichert", dontSave: "Nicht speichern", unsavedTitle: "Änderungen speichern?", unsavedText: "Ohne Speichern gehen die letzten Änderungen an diesem Projekt verloren.",
  recoverTitle: "Nicht gespeicherte Arbeit gefunden", recoverText: "Das Programm wurde beim letzten Mal unerwartet beendet. Sie können dort weitermachen, wo Sie aufgehört haben.", recover: "Arbeit wiederherstellen", discard: "Löschen",
  language: "Sprache", unit: "Einheit", inch: "Zoll", currency: "Währung", theme: "Design", system: "System", light: "Hell", dark: "Dunkel",
  welcome: "Willkommen", welcomeText: "Drei kurze Schritte; alles lässt sich später ändern.", sectorTitle: "Was schneiden Sie?", machineTitle: "Mit welcher Maschine?", presetNote: "Abstände und Plattenmaße sind Startwerte; passen Sie sie an Ihre Maschine an.",
  next: "Weiter", finish: "Starten",
  companyTitle: "Angaben auf Ausdrucken", companyText: "Erscheint nur im Schriftfeld der Dokumente, die Sie erstellen. Sie können es leer lassen.",
  companyName: "Firmenname", address: "Anschrift", phone: "Telefon", email: "E-Mail", taxOffice: "Finanzamt", taxNo: "Steuer-Nr.", drawnBy: "Erstellt von", approvedBy: "Genehmigt von",
  defaultsText: "Neue Projekte beginnen mit diesen Werten.", saveDefaults: "Aktuelle Platten und Abstände als Vorgabe speichern", general: "Allgemein", engines: "Rechenverfahren",
  badNumber: "Ungültige Zahl", selectAll: "Alles auswählen", deletePart: "Teil löschen", showParts: "Teile zeigen", showLayout: "Nesting zeigen", project: "Projekt",
  w_recovered: "Die Datei war beschädigt; der lesbare Teil wurde geladen: {0}", w_model_space_guessed: "Der Modellbereich war nicht gekennzeichnet und musste geschätzt werden.", w_count_mismatch: "Einige Objekte der Datei konnten nicht gelesen werden: {0}", w_zero_length: "{0} Objekte ohne Länge wurden übersprungen.",
  w_bad_numbers: "{0} Objekte mit ungültigen Koordinaten wurden übersprungen.", w_svg_clip: "Die Schnittmaske wurde nicht angewendet; die ganze Zeichnung wurde geladen.", w_open_cuts: "{0} offene Schnittlinien liegen in keinem Teil und werden nicht verschachtelt.", w_inner_cuts: "{0} offene Schnittlinien liegen in einem Teil und bewegen sich mit ihm.",
  w_loose_marks: "{0} Markierlinien liegen in keinem Teil und werden nicht verschachtelt.", w_self_crossing: "{0} Konturen kreuzen sich selbst und werden nicht verschachtelt.", w_skipped: "Nicht in Geometrie umgewandelt: {0}",
};

const TEXTS: Record<Language, Record<Text, string>> = { tr, en, de };
/** Dilin sayı ve tarih yazımı. */
const LOCALE: Record<Language, string> = { tr: "tr-TR", en: "en-GB", de: "de-DE" };
let language: Language = "tr";
let unit: Settings["unit"] = "mm";

export function setLocale(s: Pick<Settings, "language" | "unit">) {
  ({ language, unit } = s);
  document.documentElement.lang = language;
}

export const getLanguage = () => language;

/** Sayı ve birimi: "3 parts", "1 part", "3 adet". */
export const count = (n: number, noun: Text) => single(`${n} ${t(noun)}`);

const ONE = /(?<![\d.,])1 (label|remnant|warning|stage|sheet|program|row|revision|record|project|pc|pass(?=es)|part|piece|page|outline|order|object|line|file|cut|curve|cell|arc|hour|bridge|hole)(?:e?s)\b(?: (are|were|have|do)\b)?/g;

const EIN: Record<string, string> = {Teile: "Teil", Platten: "Platte", Löcher: "Loch", Stege: "Steg", Seiten: "Seite", Dateien: "Datei", Zeilen: "Zeile", Zellen: "Zelle", Warnungen: "Warnung", Objekte: "Objekt", Programme: "Programm", Aufträge: "Auftrag", Projekten: "Projekt", Revisionen: "Revision", Stufen: "Stufe", Etiketten: "Etikett", Schnitte: "Schnitt", Durchgänge: "Durchgang", Bögen: "Bogen", Kurven: "Kurve", Schnittlinien: "Schnittlinie", Markierlinien: "Markierlinie", Konturen: "Kontur", Datensätze: "Datensatz", Reste: "Rest", Tage: "Tag", Pflichtfelder: "Pflichtfeld"};
const TUT: Record<string, string> = {werden: "wird", wurden: "wurde", sind: "ist", haben: "hat", passen: "passt", liegen: "liegt", kreuzen: "kreuzt", aktualisieren: "aktualisiert", kommen: "kommt", konnten: "konnte", warten: "wartet"};
/** "1 Teile werden" → "1 Teil wird", "1 offene Schnittlinien liegen" → "1 offene Schnittlinie liegt". */
const EINS = new RegExp(`(?<![\\d.,])1 (offene )?(${Object.keys(EIN).join("|")})(?![\\p{L}])(?: (${Object.keys(TUT).join("|")})(?![\\p{L}]))?`, "gu");

const single = (s: string) =>
  language === "de" ? s.replace(EINS, (_, open: string | undefined, noun: string, verb?: string) => `1 ${open ?? ""}${EIN[noun]}${verb ? ` ${TUT[verb]}` : ""}`) :
  language === "en" ? s.replace(ONE, (_, noun: string, verb?: string) => `1 ${noun}${verb ? { are: " is", were: " was", have: " has", do: " does" }[verb] : ""}`) : s;

export function t(key: Text, ...args: (string | number)[]): string {
  const s = args.reduce<string>((s, a, i) => s.replace(`{${i}}`, String(a)), TEXTS[language][key]);
  // İngilizcede "1 parts", Almancada "1 Teile" olmaz; Türkçede ad zaten tekildir.
  return single(s);
}

export function warning(w: { code: string; detail: string }): string {
  const key = `w_${w.code}`;
  return key in tr ? t(key as Text, w.detail) : `${w.code} ${w.detail}`;
}

export const decimal = () => (language === "en" ? "." : ",");
export const unitName = () => (unit === "mm" ? "mm" : "in");
const INCH = 25.4;

export function num(v: number, digits = 1): string {
  return v.toLocaleString(LOCALE[language], { maximumFractionDigits: digits, useGrouping: Math.abs(v) >= 10_000 });
}

/** Milimetreyi seçili birimde yazar; birim adı eklenmez. */
export const len = (mm: number, digits?: number) => (unit === "mm" ? num(mm, digits ?? 1) : num(mm / INCH, digits ?? 3));
export const size = (s: readonly number[]) => `${len(s[0]!)} × ${len(s[1]!)}`;
export const area = (mm2: number) => (unit === "mm" ? `${num(mm2 / 1e6, 3)} m²` : `${num(mm2 / (INCH * 12) ** 2, 2)} ft²`);
export const percent = (v: number) => ({ tr: `%${num(v * 100)}`, en: `${num(v * 100)}%`, de: `${num(v * 100)} %` })[language];
export const money = (v: number, currency: string) => new Intl.NumberFormat(LOCALE[language], { style: "currency", currency, maximumFractionDigits: 2 }).format(v);
/** `2026-12-31` veya `2026-12-31 14:05` → yerel yazım. */
export const date = (s: string) => {
  const d = new Date(s.length > 10 ? s.replace(" ", "T") : `${s}T00:00`);
  return Number.isNaN(+d) ? s : new Intl.DateTimeFormat(LOCALE[language], { dateStyle: "medium", ...(s.length > 10 && { timeStyle: "short" }) }).format(d);
};
/** `a3` → `A3`, `ansi_b` → `ANSI B` */
export const paperOf = (p: string) => p.toUpperCase().replace("_", " ");
export const plain = (mm: number) => (unit === "mm" ? +mm.toFixed(4) : +(mm / INCH).toFixed(5));

/**
 * `12,5` · `12.5` · `1.234,5` · `25,4mm` · `2 cm` · `1"` · `3 1/2"` · `1/8 in` → milimetre (uzunluksa) veya düz sayı.
 * Anlaşılmayan girişte `null`.
 */
export function parse(text: string, length = true): number | null {
  const m = /^\s*([-+]?[\d.,\s]*\d(?:\s*\/\s*\d+)?|[-+]?[.,]\d+)\s*(mm|cm|m|in|inch|inç|zoll|"|”|ft|')?\s*$/i.exec(text);
  if (!m) return null;
  let body = m[1]!.trim();
  let value: number;
  const f = /^([-+]?)(?:(\d+)\s+)?(\d+)\s*\/\s*(\d+)$/.exec(body);
  if (f) {
    if (+f[4]! === 0) return null;
    value = (+(f[2] ?? 0) + +f[3]! / +f[4]!) * (f[1] === "-" ? -1 : 1);
  } else {
    if (/\s/.test(body.replace(/(\d)\s(?=\d{3}(\D|$))/g, "$1"))) return null;
    body = body.replace(/\s/g, "");
    const comma = body.lastIndexOf(","), dot = body.lastIndexOf(".");
    // İki ayraç da varsa sondaki ondalıktır; tek tür ve birden çoksa binliktir.
    const sep = comma >= 0 && dot >= 0 ? (comma > dot ? "," : ".") : (body.match(/[.,]/g) ?? []).length === 1 ? body[Math.max(comma, dot)]! : "";
    value = Number([...body].filter((c) => (c !== "," && c !== ".") || c === sep).join("").replace(",", "."));
    if ((body.split(sep || "\0").length ?? 1) > 2) return null;
  }
  if (!Number.isFinite(value)) return null;
  if (!length) return m[2] ? null : value;
  const own = (m[2] ?? (unit === "mm" ? "mm" : "in")).toLowerCase();
  const k = { mm: 1, cm: 10, m: 1000, ft: INCH * 12, "'": INCH * 12 }[own] ?? INCH;
  return value * k;
}
