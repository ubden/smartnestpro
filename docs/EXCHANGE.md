# ERP exchange format

[Türkçe](ALISVERIS.md) · [Guide](GUIDE.md#erp-connection)

One format for an ERP, or a script of your own, to send work to SmartNestPro and collect the results: `smartnestpro.exchange/1`. The same message travels two ways:

| Route | When |
|---|---|
| [Folder](#folder) | The ERP can write and read files. JSON, XML, CSV or Excel |
| [Local API](#local-api) | You can write a script or an add-on. HTTP and JSON |

It works only while the app is open. Sizes are in millimetres, dates are `2026-12-31`, files are UTF-8.

## Shortest example

Drop two files into the `in` folder: `cover.dxf` and this `job-1001.json`.

```json
{
  "schema": "smartnestpro.exchange/1",
  "id": "job-1001-1",
  "orders": [
    {
      "id": "1001",
      "number": "JOB-1001",
      "customer": { "name": "Example Steel Ltd" },
      "due": "2027-01-20",
      "lines": [{ "id": "10", "part": "p1", "quantity": 4 }]
    }
  ],
  "parts": [
    { "id": "p1", "code": "COVER", "name": "Cover", "revision": "A", "material": "SHEET-3", "drawing": { "file": "cover.dxf" } }
  ]
}
```

The order, the part and the drawing enter the app. When the sheet is cut, `cut-N-0001-….json` appears in the `out` folder.

## Rules

- **Records are matched by `id`, never by name.** Numbers, names and codes may change later; the `id` must not.
- **A message is processed once.** A second message with the same `id` is skipped. The same `id` with different content is refused. To change an order, send a new message with a new `id`.
- **The lines of an order are the full list.** A line that is missing leaves the order; a line already released or cut stays, with a warning.
- **An order that is not in the message does not change.** Send `"state": "closed"` to close it, `"cancelled"` to call it off.
- **Ownership.** The order, quantity, due date and customer belong to the ERP and cannot be edited in the app. The drawing, the nesting and the measured consumption belong to the app. If a quantity changes in the ERP, the app warns you and does not change the nesting by itself.
- **One mistake stops the whole message.** There are no half-processed messages; fix the mistake and send it again.
- Unknown fields are skipped. If a field name ever changes, the version number goes up.

## Incoming message

| Field | | Meaning |
|---|---|---|
| `schema` | required | `smartnestpro.exchange/1` |
| `id` | recommended | Id of the message. If empty, a checksum of the content is used |
| `orders[]` | | Orders or work orders |
| `parts[]` | | Parts the lines point to. A part sent earlier may be left out |
| `stock[]` | | Sheet stock |
| `stock_complete` | | If `true`, `stock` is every sheet there is; anything not listed drops to zero |

**`orders[]`**

| Field | | Meaning |
|---|---|---|
| `id` | required | Id of the order in the ERP |
| `number` | | Number shown on screen. If empty, the `id` |
| `customer` | | `{ "id": "…", "name": "…" }` |
| `due` | | Due date |
| `note` | | Written whenever it changes in the ERP; otherwise the user's note here stays |
| `state` | | `open` (the default), `closed`, `cancelled` |
| `lines[].id` | required | Id of the line, unique within the order |
| `lines[].part` | required | `parts[].id` |
| `lines[].quantity` | required | Whole number, at least 1 |
| `lines[].done` | | Quantity already made elsewhere when the order first arrives; subtracted from what is to be cut |
| `lines[].note` | | Note on the line |

**`parts[]`**

| Field | | Meaning |
|---|---|---|
| `id` | required | Id of the part |
| `code`, `name`, `revision` | | Code, name, revision |
| `next` | | Operation after cutting; shown on the report and the label |
| `material` | | The ERP's material code (`"SHEET-3"`) or the record below |
| `drawing.file` | | In a folder: a file next to the message (`cover.dxf`) or in a subfolder (`shared/cover.dxf`) |
| `drawing.data`, `drawing.name` | | Through the API: the file content in base64, and its name |

Material record: `{ "code": "SHEET-3", "name": "Sheet S235 3 mm" }`. The code is mapped once in the app, on the **Material mapping** tab. To avoid mapping, write the material and thickness directly: `{ "material": "Steel", "grade": "S235JR", "thickness": 3 }`.

A drawing may be DXF, DWG (beta), SVG, vector PDF or AI; the outline and holes of the first part are taken. A line without a drawing also comes in, and its part is chosen from the library in the app.

**`stock[]`**

| Field | | Meaning |
|---|---|---|
| `id` | required | Id of the stock record. Each heat should be its own record |
| `code`, `material` | | Code and material of the sheet |
| `heat` | | Heat (batch) number |
| `count`, `unit` | | Amount and unit. An empty unit means sheets; `kg` and `m2` are converted to sheets, rounded down |
| `width`, `height` | | Size (mm). If empty, the size in the mapping table |
| `cost` | | Price of one unit |
| `location` | | Shelf or place. If empty, the place set here stays |

## Outgoing message

One sheet, one message. `kind` says what happened:

| `kind` | Event |
|---|---|
| `released` | The nesting was released for cutting. Nothing is cut yet; quantities are the plan |
| `cut` | The sheet was cut. Quantities and consumption are real |
| `cancelled` | The release was taken back. `of` is the id of the message it takes back |
| `undone` | "Cut" was taken back. `of` is the id of the message it takes back |

If the scrapped quantity is corrected later, an `undone` comes first, then a new `cut`. If the ERP has not read the message yet, neither is sent.

```json
{
  "schema": "smartnestpro.exchange/1",
  "id": "8278e37d4a43586ea74b80f8ebb93844",
  "created": "2026-12-28T22:54:15Z",
  "kind": "cut",
  "program": {
    "number": "N-0001", "project": "Weekly steel", "machine": "Laser",
    "material": "S235", "grade": "", "thickness": 3.0,
    "started": "2026-12-28T22:50:02Z", "ended": "2026-12-28T22:52:41Z", "seconds": 159.0, "estimated": 155.0
  },
  "sheet": {
    "id": "s1", "code": "SHEET-3", "heat": "H-771", "width": 520.0, "height": 300.0,
    "yield": 0.5596, "sheets": 1.0, "m2": 0.156, "kg": 3.6738
  },
  "parts": [
    { "order": "1001", "line": "10", "part": "p1", "number": "JOB-1001", "code": "COVER", "name": "Cover",
      "good": 9, "scrap": 1, "reason": "quality", "area": 6999.0, "share": 0.8018 }
  ],
  "remnants": [
    { "code": "R-0001", "width": 300.0, "height": 210.0, "area": 63000.0, "heat": "H-771", "location": "Rack 2" }
  ],
  "report": { "name": "cut-N-0001-8278e37d.pdf" }
}
```

| Field | Meaning |
|---|---|
| `program.seconds` | Measured cutting time without stops (s). Absent if it was not measured |
| `program.estimated` | Calculated time (s) |
| `sheet.id` | The ERP's stock id. Empty if the sheet did not come from the ERP |
| `sheet.sheets` | Full sheets taken from stock: 1, or 0 when a kept remnant was cut |
| `sheet.m2`, `sheet.kg` | Area and weight used; the remnant that went back to stock is subtracted. `kg` is 0 if the density is unknown |
| `sheet.unit`, `sheet.used` | The amount in the unit entered in the mapping table, if any |
| `parts[].good`, `scrap`, `reason` | Good and scrapped quantity; reason: `quality`, `collision`, `size`, `material`, `other` |
| `parts[].share` | Share of the part area on the sheet; adds up to 1. Use it to split the consumption between orders |
| `parts[].order`, `line`, `part` | Ids from the ERP. Empty if the part did not come from the ERP |
| `remnants[]` | Remnants that entered stock. If not rectangular, `outline` lists the corners |
| `report` | Nesting report (PDF). In a folder it is next to the message; through the API it comes as base64 in `data` |

## Folder

**ERP → Add connection → File folder.** Four subfolders are created in the folder you choose. Their names follow the language of the app; existing ones are used whatever their language.

| en | tr | de | |
|---|---|---|---|
| `in` | `gelen` | `eingang` | The ERP writes here |
| `out` | `giden` | `ausgang` | The app writes here. The ERP removes or moves a file once it has read it |
| `done` | `bitti` | `fertig` | Processed messages and their drawings |
| `error` | `hata` | `fehler` | Messages that could not be read. The `.txt` file next to each one says why |

- Write the drawing first, then the message. The app reads a file once it has not changed for two seconds.
- The safest way is to write under a temporary name (`.job-1001.tmp`) and then rename.
- The app never deletes or overwrites a file.
- As long as a file is in `out`, the app assumes the ERP has not processed it, and does not replace the stock count of those sheets with the ERP's older number.

### XML

A field may be an attribute or a child element; the lists are the elements `orders`, `lines`, `parts` and `stock`.

```xml
<message schema="smartnestpro.exchange/1" id="job-1001-1">
  <orders>
    <order id="1001" number="JOB-1001" due="2027-01-20">
      <customer name="Example Steel Ltd"/>
      <lines><line id="10" part="p1" quantity="4"/></lines>
    </order>
  </orders>
  <parts>
    <part id="p1" code="COVER" name="Cover" revision="A" material="SHEET-3"><drawing file="cover.dxf"/></part>
  </parts>
</message>
```

### CSV and Excel

The first row holds the column names. The separator and the decimal sign are detected. A table with an `order` column is a list of orders, one without it is sheet stock; send the two in separate files.

```csv
order,line,customer,due,part,name,quantity,material,thickness,drawing
JOB-1001,10,Example Steel Ltd,2027-01-20,COVER,Cover,4,S235,3,cover.dxf
```

| Column | Turkish | German |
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
| `state`: open, closed, cancelled | Durum: açık, kapalı, iptal | Status: offen, geschlossen, storniert |
| `sheet` ** | Plaka Kodu | Platte, Tafel |
| `count` ** | Stok Adedi | Bestand |
| `unit` | Birim | Einheit |
| `width`, `height` | En, Boy | Breite, Länge |
| `heat` | Döküm No, Parti | Charge, Schmelze |
| `cost` | Fiyat | Preis |
| `location` | Konum, Raf | Lagerort |

\* Required in a list of orders. \*\* Required in a stock list.

If the thickness is given too, the material is taken as written; otherwise it is treated as the ERP's material code and looked up in the mapping table.

In an outgoing CSV each part and each remnant is one row (`type`: `part`, `remnant`). The separator is `;` and the decimal sign is `.`.

## Local API

**ERP → Add connection → Local API → Create key.** The key is shown once; the app keeps only its checksum. The address is shown in the same window.

- From the same computer: `http://127.0.0.1:<port>/erp/v1/`.
- From another computer on the network: only `https`, and only if "Let other computers on the network connect" is on. The computer makes its own certificate; [install it](GUIDE.md#shop-floor-board-phone-and-tv) on the client.

Send `Authorization: Bearer <key>` with every request.

| Request | |
|---|---|
| `GET /erp/v1/` | Connection check: format and app version |
| `POST /erp/v1/messages` | Incoming message (JSON or XML). The answer says how many orders, parts and sheets were processed |
| `GET /erp/v1/messages` | Results waiting. Reading does not remove them |
| `POST /erp/v1/messages/<id>/done` | "I have processed this result." It is not offered again |
| `GET /erp/v1/orders` | Orders of this connection: quantity wanted, released and cut |

```sh
curl -H "Authorization: Bearer $KEY" --data-binary @job-1001.json http://127.0.0.1:<port>/erp/v1/messages
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:<port>/erp/v1/messages
curl -H "Authorization: Bearer $KEY" -X POST http://127.0.0.1:<port>/erp/v1/messages/8278e37d4a43586ea74b80f8ebb93844/done
```

| Answer | Meaning |
|---|---|
| 200 | Processed. `repeated: true` means this message had been processed before |
| 401 | The key is missing or wrong, or the connection is off |
| 403 | This connection does not accept requests from the network |
| 409 | The same `id` came earlier with different content |
| 422 | There is a mistake in the message. `message` says what to fix, in the language of `Accept-Language` (tr, en, de) |

If no answer arrives, send the same message again with the same `id`; it is not processed twice.
