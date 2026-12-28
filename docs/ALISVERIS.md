# ERP alışveriş biçimi

[English](EXCHANGE.md) · [Kılavuz](KILAVUZ.md#erp-bağlantısı)

ERP'nin veya kendi yazdığın betiğin SmartNestPro'ya iş göndermesi ve sonucu alması için tek biçim: `smartnestpro.exchange/1`. Aynı ileti iki yoldan gider:

| Yol | Ne zaman |
|---|---|
| [Klasör](#klasör) | ERP dosya yazıp okuyabiliyorsa. JSON, XML, CSV veya Excel |
| [Yerel API](#yerel-api) | Betik veya eklenti yazabiliyorsan. HTTP ve JSON |

Yalnız program açıkken çalışır. Ölçüler milimetre, tarihler `2026-12-31`, dosyalar UTF-8'dir.

## En kısa örnek

`gelen` klasörüne iki dosya bırak: `kapak.dxf` ve aşağıdaki `is-1001.json`.

```json
{
  "schema": "smartnestpro.exchange/1",
  "id": "is-1001-1",
  "orders": [
    {
      "id": "1001",
      "number": "IE-1001",
      "customer": { "name": "Demir Çelik A.Ş." },
      "due": "2027-01-20",
      "lines": [{ "id": "10", "part": "p1", "quantity": 4 }]
    }
  ],
  "parts": [
    { "id": "p1", "code": "KAPAK", "name": "Kapak", "revision": "A", "material": "SAC-3", "drawing": { "file": "kapak.dxf" } }
  ]
}
```

Sipariş, parça ve çizim programa girer. Plaka kesilince `giden` klasöründe `cut-N-0001-….json` oluşur.

## Kurallar

- **Eşleşme `id` ile yapılır, adla değil.** Numara, ad ve kod sonradan değişebilir; `id` değişmemeli.
- **Aynı ileti bir kez işlenir.** İletinin `id`'si aynıysa ikinci gelen atlanır. Aynı `id` başka içerikle gelirse geri çevrilir. Siparişi değiştirmek için yeni `id` ile yeni ileti gönder.
- **Gönderilen siparişin satırları tam listedir.** Listede olmayan satır siparişten çıkar; yayımlanmış veya kesilmiş satır ise uyarıyla kalır.
- **İletide olmayan sipariş değişmez.** Kapatmak için `"state": "closed"`, vazgeçmek için `"cancelled"` gönder.
- **Sahiplik.** Sipariş, adet, termin ve müşteri ERP'nindir, programda değiştirilemez. Çizim, yerleşim ve ölçülen kullanım programındır. ERP'de adet değişirse program uyarır, yerleşimi kendiliğinden değiştirmez.
- **Bir hata bütün iletiyi durdurur.** Yarısı işlenmiş ileti olmaz; hatayı düzeltip yeniden gönder.
- Tanınmayan alan atlanır. Alan adı değişirse sürüm numarası artar.

## Gelen ileti

| Alan | | Anlamı |
|---|---|---|
| `schema` | zorunlu | `smartnestpro.exchange/1` |
| `id` | önerilir | İletinin kimliği. Boşsa içeriğin özeti kullanılır |
| `orders[]` | | Siparişler veya iş emirleri |
| `parts[]` | | Satırların gösterdiği parçalar. Daha önce gönderilen parça yeniden yazılmayabilir |
| `stock[]` | | Plaka stoğu |
| `stock_complete` | | `true` ise `stock` bütün plakalardır; listede olmayan sıfıra iner |

**`orders[]`**

| Alan | | Anlamı |
|---|---|---|
| `id` | zorunlu | Siparişin ERP'deki kimliği |
| `number` | | Ekranda görünen numara. Boşsa `id` |
| `customer` | | `{ "id": "…", "name": "…" }` |
| `due` | | Termin |
| `note` | | ERP'de değiştikçe yazılır; değişmediyse kullanıcının buradaki notu kalır |
| `state` | | `open` (boşsa bu), `closed`, `cancelled` |
| `lines[].id` | zorunlu | Satırın kimliği; sipariş içinde tek |
| `lines[].part` | zorunlu | `parts[].id` |
| `lines[].quantity` | zorunlu | Tam sayı, en az 1 |
| `lines[].done` | | Sipariş ilk geldiğinde başka yerde üretilmiş adet; kesilecekten düşülür |
| `lines[].note` | | Satır notu |

**`parts[]`**

| Alan | | Anlamı |
|---|---|---|
| `id` | zorunlu | Parçanın kimliği |
| `code`, `name`, `revision` | | Kod, ad, revizyon |
| `next` | | Kesimden sonraki işlem; föyde ve etikette görünür |
| `material` | | ERP'nin malzeme kodu (`"SAC-3"`) veya aşağıdaki kayıt |
| `drawing.file` | | Klasörde: iletinin yanındaki dosya (`kapak.dxf`) veya alt klasör (`ortak/kapak.dxf`) |
| `drawing.data`, `drawing.name` | | API'de: dosyanın base64 içeriği ve adı |

Malzeme kaydı: `{ "code": "SAC-3", "name": "Sac S235 3 mm" }`. Kod programda **Malzeme eşleme** sekmesinde bir kez eşlenir. Eşlemeye gerek bırakmamak için malzemeyi ve kalınlığı doğrudan yaz: `{ "material": "Çelik", "grade": "S235JR", "thickness": 3 }`.

Çizim DXF, DWG (beta), SVG, vektör PDF veya AI olabilir; ilk parçanın dış hattı ve delikleri alınır. Çizimi olmayan satır da gelir, parçası programda kütüphaneden seçilir.

**`stock[]`**

| Alan | | Anlamı |
|---|---|---|
| `id` | zorunlu | Stok kaydının kimliği. Her döküm ayrı kayıt olmalı |
| `code`, `material` | | Plakanın kodu ve malzemesi |
| `heat` | | Döküm (parti) numarası |
| `count`, `unit` | | Miktar ve birim. Birim boşsa plaka; `kg` ve `m2` plakaya çevrilir, küsurat aşağı yuvarlanır |
| `width`, `height` | | En ve boy (mm). Boşsa eşleme tablosundaki ölçü |
| `cost` | | Bir birimin fiyatı |
| `location` | | Raf veya depo yeri. Boşsa buradaki yer kalır |

## Giden ileti

Bir plaka, bir ileti. `kind` ne olduğunu söyler:

| `kind` | Olay |
|---|---|
| `released` | Yerleşim kesime yayımlandı. Henüz kesilmedi; adetler plandır |
| `cut` | Plaka kesildi. Adetler ve kullanım gerçektir |
| `cancelled` | Yayım geri alındı. `of`, geri alınan iletinin kimliğidir |
| `undone` | "Kesildi" geri alındı. `of`, geri alınan iletinin kimliğidir |

Bozuk adet sonradan düzeltilirse önce `undone`, sonra yeni bir `cut` gelir. ERP geri alınan iletiyi daha okumadıysa ikisi de hiç gitmez.

```json
{
  "schema": "smartnestpro.exchange/1",
  "id": "8278e37d4a43586ea74b80f8ebb93844",
  "created": "2026-12-28T22:54:15Z",
  "kind": "cut",
  "program": {
    "number": "N-0001", "project": "Demir çelik haftalık", "machine": "Lazer",
    "material": "S235", "grade": "", "thickness": 3.0,
    "started": "2026-12-28T22:50:02Z", "ended": "2026-12-28T22:52:41Z", "seconds": 159.0, "estimated": 155.0
  },
  "sheet": {
    "id": "s1", "code": "SAC-3", "heat": "H-771", "width": 520.0, "height": 300.0,
    "yield": 0.5596, "sheets": 1.0, "m2": 0.156, "kg": 3.6738
  },
  "parts": [
    { "order": "1001", "line": "10", "part": "p1", "number": "IE-1001", "code": "KAPAK", "name": "Kapak",
      "good": 9, "scrap": 1, "reason": "quality", "area": 6999.0, "share": 0.8018 }
  ],
  "remnants": [
    { "code": "R-0001", "width": 300.0, "height": 210.0, "area": 63000.0, "heat": "H-771", "location": "Raf 2" }
  ],
  "report": { "name": "cut-N-0001-8278e37d.pdf" }
}
```

| Alan | Anlamı |
|---|---|
| `program.seconds` | Ölçülen kesim süresi, duruşlar hariç (sn). Ölçülmediyse alan yoktur |
| `program.estimated` | Hesaplanan süre (sn) |
| `sheet.id` | ERP'nin stok kimliği. Plaka ERP'den gelmediyse boş |
| `sheet.sheets` | Stoktan düşen tam plaka: 1; saklanan bir artık kesildiyse 0 |
| `sheet.m2`, `sheet.kg` | Kullanılan alan ve ağırlık; stoğa dönen artık düşülmüştür. Yoğunluk bilinmiyorsa `kg` 0'dır |
| `sheet.unit`, `sheet.used` | Eşleme tablosunda birim yazıldıysa o birimdeki miktar |
| `parts[].good`, `scrap`, `reason` | Sağlam ve bozuk adet; neden: `quality`, `collision`, `size`, `material`, `other` |
| `parts[].share` | Parçaların plakadaki alan payı; toplamı 1'dir. Kullanımı siparişlere bölmek için |
| `parts[].order`, `line`, `part` | ERP'nin kimlikleri. Parça ERP'den gelmediyse boş |
| `remnants[]` | Stoğa giren artıklar. Dikdörtgen değilse `outline` köşeleridir |
| `report` | Yerleşim raporu (PDF). Klasörde iletinin yanındadır, API'de `data` alanında base64 gelir |

## Klasör

**ERP → Bağlantı ekle → Dosya klasörü.** Seçilen klasörde dört alt klasör açılır. Adları programın dilindedir; önceden varsa hangi dilde olursa olsun kullanılır.

| tr | en | de | |
|---|---|---|---|
| `gelen` | `in` | `eingang` | ERP buraya yazar |
| `giden` | `out` | `ausgang` | Program buraya yazar. ERP okuduğu dosyayı kaldırır veya taşır |
| `bitti` | `done` | `fertig` | İşlenen iletiler ve çizimleri |
| `hata` | `error` | `fehler` | Okunamayan iletiler. Yanındaki `.txt` dosyası nedenini yazar |

- Önce çizimi, sonra iletiyi yaz. Program iki saniyedir değişmeyen dosyayı okur.
- Dosyayı geçici adla (`.is-1001.tmp`) yazıp sonra yeniden adlandırmak en güvenli yoldur.
- Program hiçbir dosyayı silmez ve üstüne yazmaz.
- `giden`deki dosya durdukça program ERP'nin onu işlemediğini varsayar; o plakaların stok sayısını ERP'nin eski sayısıyla değiştirmez.

### XML

Alanlar öznitelik veya alt öge olabilir; listeler `orders`, `lines`, `parts`, `stock` ögeleridir.

```xml
<message schema="smartnestpro.exchange/1" id="is-1001-1">
  <orders>
    <order id="1001" number="IE-1001" due="2027-01-20">
      <customer name="Demir Çelik A.Ş."/>
      <lines><line id="10" part="p1" quantity="4"/></lines>
    </order>
  </orders>
  <parts>
    <part id="p1" code="KAPAK" name="Kapak" revision="A" material="SAC-3"><drawing file="kapak.dxf"/></part>
  </parts>
</message>
```

### CSV ve Excel

İlk satır sütun adlarıdır. Ayraç ve ondalık işareti kendiliğinden anlaşılır. İçinde `order` sütunu olan tablo sipariş, olmayan tablo plaka stoğudur; ikisi ayrı dosyada gönderilir.

```csv
Sipariş No;Satır;Müşteri;Termin;Parça Kodu;Parça Adı;Adet;Malzeme;Kalınlık (mm);Çizim
IE-1001;10;Demir Çelik A.Ş.;20.01.2027;KAPAK;Kapak;4;S235;3;kapak.dxf
```

| Sütun | Türkçe | Almanca |
|---|---|---|
| `order` * | Sipariş No, İş Emri No | Auftrag |
| `line` | Satır, Kalem | Position, Pos |
| `customer` | Müşteri | Kunde |
| `due` | Termin, Teslim Tarihi | Liefertermin |
| `part` * | Parça Kodu, Stok Kodu | Teil, Artikelnummer |
| `name` | Parça Adı | Bezeichnung |
| `revision` | Revizyon | Revision |
| `quantity` * | Adet, Miktar | Menge, Stückzahl |
| `done` | Üretilen | Gefertigt |
| `material` | Malzeme, Malzeme Kodu | Werkstoff |
| `grade` | Kalite | Güte |
| `thickness` | Kalınlık | Dicke |
| `drawing` | Çizim, Dosya | Zeichnung, Datei |
| `next` | Sonraki İşlem | Nächster Arbeitsgang |
| `note` | Not, Açıklama | Bemerkung |
| `state` | Durum: açık, kapalı, iptal | Status: offen, geschlossen, storniert |
| `sheet` ** | Plaka Kodu | Platte, Tafel |
| `count` ** | Stok Adedi | Bestand |
| `unit` | Birim | Einheit |
| `width`, `height` | En, Boy | Breite, Länge |
| `heat` | Döküm No, Parti | Charge, Schmelze |
| `cost` | Fiyat | Preis |
| `location` | Konum, Raf | Lagerort |

\* Sipariş tablosunda zorunlu. \*\* Stok tablosunda zorunlu.

Kalınlık da yazılıysa malzeme doğrudan alınır; yazılmadıysa ERP'nin malzeme kodu sayılır ve eşleme tablosuna bakılır.

Giden CSV'de her parça ve artık bir satırdır (`type`: `part`, `remnant`). Ayraç `;`, ondalık `.` işaretidir.

## Yerel API

**ERP → Bağlantı ekle → Yerel API → Anahtar üret.** Anahtar bir kez gösterilir, programda yalnız özeti saklanır. Adres aynı pencerede yazar.

- Aynı bilgisayardan `http://127.0.0.1:<kapı>/erp/v1/`.
- Ağdaki başka bilgisayardan yalnız `https` ve yalnız "Ağdaki başka bilgisayarlar da bağlanabilsin" açıksa. Sertifikayı bilgisayar kendisi üretir; istemcide [sertifikayı kur](KILAVUZ.md#atölye-pano-telefon-ve-televizyon).

Her istekte `Authorization: Bearer <anahtar>` gönder.

| İstek | |
|---|---|
| `GET /erp/v1/` | Bağlantı denemesi: biçim, program sürümü |
| `POST /erp/v1/messages` | Gelen ileti (JSON veya XML). Yanıt: kaç sipariş, parça ve plaka işlendi |
| `GET /erp/v1/messages` | Bekleyen sonuçlar. Okumak silmez |
| `POST /erp/v1/messages/<id>/done` | "Bu sonucu işledim." Bir daha gelmez |
| `GET /erp/v1/orders` | Bu bağlantının siparişleri: istenen, yayımlanan ve kesilen adet |

```sh
curl -H "Authorization: Bearer $ANAHTAR" --data-binary @is-1001.json http://127.0.0.1:<kapı>/erp/v1/messages
curl -H "Authorization: Bearer $ANAHTAR" http://127.0.0.1:<kapı>/erp/v1/messages
curl -H "Authorization: Bearer $ANAHTAR" -X POST http://127.0.0.1:<kapı>/erp/v1/messages/8278e37d4a43586ea74b80f8ebb93844/done
```

| Yanıt | Anlamı |
|---|---|
| 200 | İşlendi. `repeated: true` ise bu ileti daha önce işlenmişti |
| 401 | Anahtar yok, yanlış veya bağlantı kapalı |
| 403 | Bu bağlantı ağdan gelen isteğe açık değil |
| 409 | Aynı `id` başka içerikle daha önce geldi |
| 422 | İletide hata var. `message` neyi düzelteceğini yazar; dili `Accept-Language` ile seçilir (tr, en, de) |

Yanıt gelmezse aynı iletiyi aynı `id` ile yeniden gönder; iki kez işlenmez.
