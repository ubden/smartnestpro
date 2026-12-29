<p align="center"><img src="docs/gorsel/banner-de.png" alt="SmartNestPro: quelloffenes Nesting. Powered by Ubden®" width="100%"></p>

<p align="center">
  <b>Top #1: quelloffenes Nesting für Blech, Platten, Stoff, Leder und Schilder.</b><br>
  Zeichnung ablegen, und sie wird auf der Platte angeordnet; technische Zeichnung, Etikett, Angebot und Maschinencode kommen aus demselben Programm. Alles bleibt auf Ihrem Rechner.
</p>

<p align="center">
  <a href="https://github.com/ubden/smartnestpro/releases/latest"><img src="https://img.shields.io/github/v/release/ubden/smartnestpro?label=Version&color=c2410c" alt="Version"></a>
  <a href="https://github.com/ubden/smartnestpro/actions/workflows/test.yml"><img src="https://github.com/ubden/smartnestpro/actions/workflows/test.yml/badge.svg?branch=main" alt="Tests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Lizenz-GPL--3.0-1c2429" alt="Lizenz: GPL-3.0"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-59646c" alt="Windows, macOS, Linux">
  <a href="https://www.ubden.com"><img src="https://img.shields.io/badge/Powered%20by-Ubden%C2%AE-1c2429" alt="Powered by Ubden®"></a>
</p>

<p align="center"><a href="https://ubden.github.io/smartnestpro/"><b>Im Browser ausprobieren</b></a> · <a href="#installation">Installation</a> · <a href="docs/GUIDE.md">Handbuch (Englisch)</a> · <a href="https://www.ubden.com/services/software-development/products/smartnestpro">Produktseite</a></p>

<p align="center"><a href="README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <b>Deutsch</b></p>

---

![Eine verschachtelte Platte](docs/gorsel/yerlesim-de.png)

## Was das Programm kann

| | |
|---|---|
| **Liest Ihre Zeichnungen** | DXF, DWG (Beta), SVG, Vektor-PDF und AI, LightBurn (Beta), Teilelisten aus Excel und CSV. Schließt offene Enden, entfernt doppelte Linien und lässt Sie das echte Maß bestätigen. |
| **Verschachtelt echte Formen** | Teile in Löchern, Reste zuerst, unregelmäßige und fehlerhafte Platten, Verschieben und Fixieren von Hand. Jedes Ergebnis wird erst nach einer eigenen Prüfung angezeigt. |
| **Passt zu Ihrer Schneidart** | Freie Form, Plattensäge, Stangen und Profile, Stoff und Leder. Fertige Einstellungen, Materialien und ein Beispiel für zehn Branchen. |
| **Behält die Werkstatt im Blick** | Aufträge, Lager, Reste und eine Teilebibliothek mit Revisionen. Ist eine Platte geschnitten, sinkt der Bestand, und der Rest kommt mit eigener Nummer zurück. |
| **Liefert die Papiere** | Technische Zeichnungen mit Schriftfeld, Nestingblätter, Schnittlisten, Etiketten mit QR- und Strichcode, nummerierte Angebote. |
| **Spricht mit der Maschine** | Schnittfuge, An- und Auslauf, Reihenfolge, Mikrostege, gemeinsamer Schnitt, Simulation. LinuxCNC / QtPlasmaC, GRBL, Hypertherm EDGE Connect und allgemeiner ISO-Code. |
| **Bringt den Auftrag ans Ziel** | Legt Dateien in einen Netzordner (NAS), auf einen FTP-/SFTP-Server oder auf eine FluidNC-, grblHAL-, Duet- oder MASSO-Steuerung, gibt Partnern eine ZIP, die sich ohne das Programm öffnet, und druckt Etiketten auf einem Zebra-kompatiblen Netzwerkdrucker. Startet nie eine Maschine. |
| **Zeigt die Werkstatt** | Telefone, Tablets und ein Fernseher an der Wand verbinden sich über das lokale Netz, ohne App. Nächster Auftrag, Gründe für Stillstand, Ausschuss, eingelagerte Reste und eine Live-Tafel mit gefährdeten Terminen. |
| **Liest die Maschine** | Erkennt selbst, ob eine Maschine läuft, wartet oder gestört ist: MTConnect, FluidNC, Duet, MASSO, LinuxCNC. Erfasst den Zuschnitt, wenn der Programmname genau der gesendeten Datei entspricht. Für Maschinen ohne Schnittstelle genügt ein Strommesser von Shelly; der gemessene Strom fließt in die Kosten ein. Es wird nur gelesen, die Maschine erhält keine Befehle. |
| **Vergleicht Maschinen** | Zeit und Kosten desselben Auftrags auf jeder Maschine nebeneinander. Bericht über wirkliche ÷ geschätzte Zeit, Stillstand und Ausschuss; aus gemessenen Zuschnitten schlägt das Programm eine Zeitkorrektur vor, die Sie bestätigen. |
| **Verbindet sich mit dem ERP** | Aufträge, Zeichnungen und Plattenbestand kommen aus dem ERP; Gutteile, Ausschuss, Verbrauch und Reste gehen zurück. Odoo 19, ERPNext und Fulcrum sind eingebaut; für jedes andere genügt [ein Dateiordner oder die lokale API](docs/EXCHANGE.md). Ändert sich im ERP eine Menge, warnt das Programm und ändert Ihr Nesting nie von selbst. |

> Die letzten fünf Zeilen sind im Download 1.0.1 noch nicht enthalten; sie kommen mit der nächsten Version.

Ihre Dateien bleiben auf Ihrem Rechner, solange Sie nicht selbst eine Maschine, einen Partner oder einen Drucker eintragen und auf Senden klicken. Schalten Sie den Werkstattbildschirm ein, sehen die Aufträge nur von Ihnen bestätigte Geräte und nur im lokalen Netz. Eine ERP-Verbindung besteht nur, wenn Sie sie eintragen, und spricht nur mit der eingegebenen Adresse. Kein Konto, kein Abo, keine Werbung. Deutsch, Englisch und Türkisch, Millimeter und Zoll.

<table>
  <tr>
    <td width="50%"><img src="docs/gorsel/kesim-yolu-de.png" alt="Schneidweg und Simulation"><br><b>Schneidweg.</b> Reihenfolge, Einstiche und Eilgänge direkt auf der Platte abspielen.</td>
    <td width="50%"><img src="docs/gorsel/olcu-onayi-de.png" alt="Maßprüfung"><br><b>Maßprüfung.</b> Eine falsche Einheit fällt auf, bevor sie Material kostet.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/teknik-resim-de.png" alt="Technische Zeichnung mit Schriftfeld"><br><b>Technische Zeichnung.</b> Maße, Löcher und Ihr Schriftfeld sind schon eingetragen.</td>
    <td><img src="docs/gorsel/maliyet-de.png" alt="Kosten und Angebot"><br><b>Kosten.</b> Jeder Betrag zeigt seine Berechnung und wird mit einem Klick zum Angebot.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/atolye-pano-de.png" alt="Live-Tafel der Werkstatt"><br><b>Werkstatttafel.</b> Was geschnitten wird, ob die Maschine wirklich läuft und wann sie fertig wird.</td>
    <td><img src="docs/gorsel/atolye-telefon-de.png" alt="Bedienerbildschirm auf dem Telefon"><br><b>Bedienerbildschirm auf dem Telefon.</b> Nächster Auftrag, Gründe für Stillstand und Tafel, ohne App.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/makineler-de.png" alt="Seite Maschinen"><br><b>Maschinen.</b> Jede Maschine hat eigene Verbindung, Einstellungen und Regel für Dateinamen.</td>
    <td><img src="docs/gorsel/makine-kiyasi-de.png" alt="Maschinenvergleich"><br><b>Maschinenvergleich.</b> Welche Maschine den Auftrag schneller und welche ihn günstiger schafft.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/erp-de.png" alt="Seite ERP"><br><b>ERP.</b> Verbindungen, im ERP geänderte Aufträge und wartende Ergebnisse.</td>
    <td><img src="docs/gorsel/erp-giden-de.png" alt="An das ERP gesendete Ergebnisse"><br><b>Erst zur Probe.</b> Sie sehen, was ins ERP geschrieben würde, bevor etwas geschrieben wird.</td>
  </tr>
</table>

## Installation

Vor der Installation können Sie das Programm [im Browser ausprobieren](https://ubden.github.io/smartnestpro/). Die Demo hat eingeschränkte Funktionen, ohne Maschinenanbindung, Werkstattanzeige und ERP, und Ihre Dateien verlassen die Seite nicht. Die Pakete stehen auf der [Seite der neuesten Version](https://github.com/ubden/smartnestpro/releases/latest).

| System | Datei | So geht es |
|---|---|---|
| **Windows** 10, 11, Server 2019+ | `…_x64-setup.exe` | Doppelklicken. Administratorrechte sind nicht nötig. |
| Windows ohne Internet | `…_x64-offline-setup.exe` | Enthält die WebView2-Komponente. |
| Windows ohne Installation | `…_x64-portable.zip` | Entpacken und `SmartNestPro.exe` starten. |
| **macOS** 12+ | `…_universal.dmg` | In den Ordner Programme ziehen. Eine Datei für Apple Silicon und Intel. |
| **Linux** (Ubuntu 22.04, Debian 12 und neuer) | `.AppImage`, `.deb`, `.rpm` | `chmod +x SmartNestPro_*.AppImage`, dann starten |
| Befehlszeile | `snp_…` | `snp teile/ --plate 3000x1500 --output nesting.dxf` |

**Falls beim ersten Start eine Warnung erscheint:** Die Pakete sind noch nicht signiert.

- **Windows:** Wählen Sie bei „Der Computer wurde durch Windows geschützt“ *Weitere Informationen* → *Trotzdem ausführen*.
- **macOS:** Versuchen Sie einmal, das Programm zu öffnen, und gehen Sie dann zu *Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen*.

Um einen Download zu prüfen, vergleichen Sie ihn mit seiner Prüfsumme in `SHA256SUMS.txt`.

**Sprache:** Deutsch ist ab Version 1.0.1 enthalten; Version 1.0.0 gibt es nur auf Englisch und Türkisch.

**Aktualisierung:** *Einstellungen → Über* zeigt Ihre Version und fragt GitHub nach einer neuen. Ohne Ihre Erlaubnis stellt das Programm von sich aus keine Verbindung her.

## Das erste Nesting in drei Schritten

1. Legen Sie Ihre Zeichnungen im Fenster ab.
2. Bestätigen Sie die Maße.
3. Nehmen Sie das Nesting; es wird besser, bis die Zeit um ist. Mit **Strg+E** geben Sie es aus.

Einzelheiten stehen im [Handbuch](docs/GUIDE.md), derzeit auf Englisch und Türkisch.

## Gut zu wissen

- **Die mitgelieferten Postprozessoren wurden an keiner echten Maschine erprobt.** Das Programm liest den geschriebenen Code zurück und vergleicht ihn mit dem Weg; fahren Sie vor dem ersten Schnitt trotzdem einen Leerlauf.
- **Maschinenverbindungen und Werkstattbildschirm wurden nicht an echten Geräten erprobt.** Die Verbindungen wurden mit simulierten Servern geprüft, der Bildschirm im Browser in Telefon-, Tablet- und Fernsehgröße.
- Das Lesen von DWG- und LightBurn-Dateien ist im Betastadium.
- Die Verbindungen zu Odoo und ERPNext wurden mit echten, leeren Installationen von Odoo 19 und ERPNext 16 erprobt. Die Jobkarten in ERPNext und die gesamte Verbindung zu Fulcrum wurden nur gegen eine Simulation geprüft.
- Zeichnungen sind nach dem Muster von ISO 5457, ISO 7200 und ASME aufgebaut; eine Konformitätsbescheinigung gibt es nicht.
- **Die Geschwindigkeit wurde nur mit Deepnest verglichen.** In [20 Aufträgen](bench/sonuc-deepnest.md) erreichte SmartNestPro das Ergebnis, das Deepnest in 10 Minuten findet, jedes Mal innerhalb von 30 Sekunden; in 17 Aufträgen war das mindestens 5-mal früher als bei Deepnest, in 3 Aufträgen war Deepnest schneller. Nach zwei Minuten brauchte es im Median 10 % weniger Platte. Mit kommerziellen Programmen haben wir nicht verglichen.

## Entwicklung

Der Kern ist in Rust geschrieben, die Hülle nutzt Tauri, die Oberfläche React und WebGL2, die Daten liegen in SQLite. Build-Schritte und Regeln stehen in [CONTRIBUTING.md](CONTRIBUTING.md).

| Ordner | Inhalt |
|---|---|
| `crates/geom`, `crates/import` | Geometrie, Reparatur und Lesen von Dateien |
| `crates/engine` | Wettlauf der Nesting-Kerne und unabhängige Prüfung |
| `crates/cam`, `crates/export` | Schneidwege, Postprozessoren, Dokumente und Etiketten |
| `crates/link` | Maschinen- und ERP-Verbindungen, Produktionspaket und lokaler Server des Werkstattbildschirms |
| `crates/app`, `crates/cli`, `crates/web` | Programmkern, Befehlszeile, Browser |
| `ui`, `apps/desktop` | Oberfläche und Desktop-Hülle |

Für das Nesting werden [Nestbolt](https://github.com/skulitom/Nestbolt), [Dunnock](https://github.com/Polhem-AB/dunnock) und [PackingSolver](https://github.com/fontanf/packingsolver) verwendet. Alle Bestandteile und ihre Lizenzen: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Lizenz und Bedingungen

Freie Software unter der [GPL-3.0](LICENSE): Sie dürfen das Programm kostenlos beruflich nutzen, ändern und unter derselben Lizenz weitergeben. Was Sie damit erstellen, gehört Ihnen. Die Namen „Ubden®“ und „SmartNestPro“ sind Marken und nicht Teil der Lizenz. [Nutzungsbedingungen](docs/NUTZUNGSBEDINGUNGEN.md) · [Sicherheit](SECURITY.md) · [Code signing policy](CODE_SIGNING.md)

## Support

Probleme und Ideen: [GitHub Issues](https://github.com/ubden/smartnestpro/issues) · E-Mail: [support@ubden.com](mailto:support@ubden.com) · Web: [www.ubden.com](https://www.ubden.com)

<p align="center"><b>Powered by <a href="https://www.ubden.com">Ubden®</a></b><br><sub>© 2026 Ubden®</sub></p>
