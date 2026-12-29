<p align="center"><img src="docs/gorsel/banner-en.png" alt="SmartNestPro: open-source nesting. Powered by Ubden®" width="100%"></p>

<p align="center">
  <b>Top #1 open-source nesting for sheet metal, panels, fabric, leather and signs.</b><br>
  Drop a drawing and it is laid out on the sheet; technical drawings, labels, quotes and machine code come from the same app. Everything stays on your computer.
</p>

<p align="center">
  <a href="https://github.com/ubden/smartnestpro/releases/latest"><img src="https://img.shields.io/github/v/release/ubden/smartnestpro?label=version&color=c2410c" alt="Version"></a>
  <a href="https://github.com/ubden/smartnestpro/actions/workflows/test.yml"><img src="https://github.com/ubden/smartnestpro/actions/workflows/test.yml/badge.svg?branch=main" alt="Tests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-1c2429" alt="Licence: GPL-3.0"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-59646c" alt="Windows, macOS, Linux">
  <a href="https://www.ubden.com"><img src="https://img.shields.io/badge/Powered%20by-Ubden%C2%AE-1c2429" alt="Powered by Ubden®"></a>
</p>

<p align="center"><a href="https://ubden.github.io/smartnestpro/"><b>Try it in your browser</b></a> · <a href="#installation">Installation</a> · <a href="docs/GUIDE.md">User guide</a> · <a href="https://www.ubden.com/services/software-development/products/smartnestpro">Product page</a></p>

<p align="center"><b>English</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a></p>

---

![A nested sheet](docs/gorsel/yerlesim-en.png)

## What it does

| | |
|---|---|
| **Reads your drawings** | DXF, DWG (beta), SVG, vector PDF and AI, LightBurn (beta), Excel and CSV part lists. Repairs open ends and duplicate lines, and asks you to confirm the real size. |
| **Nests true shapes** | Parts inside holes, remnants first, irregular sheets and sheets with defects, moving and pinning by hand. No result is shown before it passes a separate check. |
| **Fits your way of cutting** | Free shape, panel saw, bars and profiles, fabric and leather. Ready settings, materials and a sample job for ten trades. |
| **Keeps track of the shop** | Orders, stock, remnants and a part library with revisions. Mark a sheet as cut: stock goes down and the remnant returns with its own number. |
| **Prints the paperwork** | Technical drawings with a title block, nesting reports, cutting lists, labels with QR and barcodes, numbered quotes. |
| **Talks to the machine** | Kerf, leads, order, micro-joints, common-line cutting, simulation. LinuxCNC / QtPlasmaC, GRBL, Hypertherm EDGE Connect and generic ISO code. |
| **Delivers the job** | Puts files in a network folder (NAS), on an FTP / SFTP server or on a FluidNC, grblHAL, Duet or MASSO controller, gives partners one ZIP that opens without the app, and prints labels on a Zebra-compatible network printer. It never starts a machine. |
| **Shows the shop floor** | Phones, tablets and a wall TV connect over the local network, with no app to install. Next job, reasons for stops, scrap, remnants put on a shelf, and a live board with the orders at risk. |
| **Reads the machine** | Sees by itself whether a machine is running, waiting or in fault: MTConnect, FluidNC, Duet, MASSO, LinuxCNC. Records the cut when the program name is exactly the file you sent. For a machine without an interface a Shelly power meter is enough, and measured electricity goes into the cost. It only reads and sends the machine no commands. |
| **Compares machines** | Time and cost of the same job on each machine, side by side. Reports on actual ÷ estimated time, stops and scrap; measured cuts suggest a time correction, and you approve it. |
| **Connects to your ERP** | Orders, drawings and sheet stock come from the ERP; good, scrapped, used and left over go back. Odoo 19, ERPNext and Fulcrum are built in; for any other, [a file folder or the local API](docs/EXCHANGE.md) is enough. If a quantity changes in the ERP it warns you and never changes your nesting by itself. |

> The last five rows are not in the 1.0.1 download yet; they arrive with the next release.

Your files stay on your computer unless you add a machine, a partner or a printer and press Send. If you turn on the shop floor screen, only devices you approve see the jobs, and only on your local network. An ERP connection works only if you add it, and talks only to the address you type. No account, no subscription, no ads. English, Turkish and German, millimetres and inches.

<table>
  <tr>
    <td width="50%"><img src="docs/gorsel/kesim-yolu-en.png" alt="Toolpath and simulation"><br><b>Toolpath.</b> Play the order, pierces and rapid moves on the sheet.</td>
    <td width="50%"><img src="docs/gorsel/olcu-onayi-en.png" alt="Size check"><br><b>Size check.</b> A wrong unit is caught before it wastes material.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/teknik-resim-en.png" alt="Technical drawing with title block"><br><b>Technical drawing.</b> Dimensions, holes and your title block are filled in.</td>
    <td><img src="docs/gorsel/maliyet-en.png" alt="Costs and quote"><br><b>Costs.</b> Every amount shows how it was calculated and becomes a quote with one click.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/atolye-pano-en.png" alt="Live shop floor board"><br><b>Shop floor board.</b> What is being cut, whether the machine is really running and when it will finish.</td>
    <td><img src="docs/gorsel/atolye-telefon-en.png" alt="Operator screen on a phone"><br><b>Operator screen on a phone.</b> Next job, reasons for stops and the board, with no app to install.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/makineler-en.png" alt="Machines page"><br><b>Machines.</b> Each machine has its own connection, settings and file name rule.</td>
    <td><img src="docs/gorsel/makine-kiyasi-en.png" alt="Machine comparison"><br><b>Machine comparison.</b> See which machine does the job faster and which one cheaper.</td>
  </tr>
  <tr>
    <td><img src="docs/gorsel/erp-en.png" alt="ERP page"><br><b>ERP.</b> Connections, orders changed in the ERP and results waiting.</td>
    <td><img src="docs/gorsel/erp-giden-en.png" alt="Results sent to the ERP"><br><b>Trial first.</b> See what would be written to the ERP before anything is.</td>
  </tr>
</table>

## Installation

You can [try it in your browser](https://ubden.github.io/smartnestpro/) before installing. The demo has limited features, without machine connections, the shop floor screen or ERP, and your files never leave the page. Packages are on the [latest release page](https://github.com/ubden/smartnestpro/releases/latest).

| System | File | How |
|---|---|---|
| **Windows** 10, 11, Server 2019+ | `…_x64-setup.exe` | Double-click. No administrator rights needed. |
| Windows, no internet | `…_x64-offline-setup.exe` | Includes the WebView2 component. |
| Windows, no installation | `…_x64-portable.zip` | Unzip and run `SmartNestPro.exe`. |
| **macOS** 12+ | `…_universal.dmg` | Drag to Applications. One file for Apple Silicon and Intel. |
| **Linux** (Ubuntu 22.04, Debian 12 and later) | `.AppImage`, `.deb`, `.rpm` | `chmod +x SmartNestPro_*.AppImage`, then run it |
| Command line | `snp_…` | `snp parts/ --plate 3000x1500 --output nesting.dxf` |

**If you see a warning at first start:** the packages are not signed yet.

- **Windows:** on "Windows protected your PC" choose *More info* → *Run anyway*.
- **macOS:** try to open the app once, then go to *System Settings → Privacy & Security → Open Anyway*.

To verify a download, compare it with its checksum in `SHA256SUMS.txt`.

**Updates:** *Settings → About* shows your version and checks GitHub for a new one. Without your permission, the app makes no connection of its own.

## Your first nesting in three steps

1. Drop your drawings onto the window.
2. Confirm the sizes.
3. Get the nesting; it improves until time is up. Export it with **Ctrl+E**.

Details are in the [user guide](docs/GUIDE.md).

## Good to know

- **The bundled posts have not been tried on a real machine.** The software reads the written code back and compares it with the path, but do a dry run before your first cut.
- **Machine connections and the shop floor screen have not been tried on real devices.** The connections were tested against simulated servers, the screen in a browser at phone, tablet and TV sizes.
- Reading DWG and LightBurn files is in beta.
- The Odoo and ERPNext connections were tried with real, empty installations of Odoo 19 and ERPNext 16; job cards in ERPNext and the whole Fulcrum connection were only tested against a simulation.
- Drawings are laid out after ISO 5457, ISO 7200 and ASME; there is no certificate of conformity.
- **Speed was measured against Deepnest only.** In [20 jobs](bench/sonuc-deepnest.md), SmartNestPro reached the result Deepnest finds in 10 minutes within 30 seconds every time; in 17 jobs that was at least 5 times sooner than Deepnest, in 3 jobs Deepnest was quicker. After two minutes it used a median 10% less sheet. We have not compared it with commercial programs.

## Development

The core is written in Rust, the shell uses Tauri, the interface React and WebGL2, and data is kept in SQLite. Build steps and rules are in [CONTRIBUTING.md](CONTRIBUTING.md).

| Folder | Content |
|---|---|
| `crates/geom`, `crates/import` | Geometry, repair and file reading |
| `crates/engine` | Engine race and independent check |
| `crates/cam`, `crates/export` | Toolpaths, posts, documents and labels |
| `crates/link` | Machine and ERP connections, production package and the local server of the shop floor screen |
| `crates/app`, `crates/cli`, `crates/web` | Application core, command line, browser |
| `ui`, `apps/desktop` | Interface and desktop shell |

Nesting uses the engines [Nestbolt](https://github.com/skulitom/Nestbolt), [Dunnock](https://github.com/Polhem-AB/dunnock) and [PackingSolver](https://github.com/fontanf/packingsolver). All components and their licences: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Licence and terms

Free software under [GPL-3.0](LICENSE): use it at work for free, change it, and share it under the same licence. What you make with it is yours. The names "Ubden®" and "SmartNestPro" are trademarks and not covered by the licence. [Terms of use](docs/TERMS.md) · [Security](SECURITY.md) · [Code signing policy](CODE_SIGNING.md)

## Support

Problems and ideas: [GitHub Issues](https://github.com/ubden/smartnestpro/issues) · E-mail: [support@ubden.com](mailto:support@ubden.com) · Web: [www.ubden.com](https://www.ubden.com)

<p align="center"><b>Powered by <a href="https://www.ubden.com">Ubden®</a></b><br><sub>© 2026 Ubden®</sub></p>
