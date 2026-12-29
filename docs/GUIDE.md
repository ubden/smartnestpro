# SmartNestPro user guide

[Türkçe](KILAVUZ.md) · [Installation](../README.md#installation) · [Terms of use](TERMS.md)

## First start

Three short steps: language and unit, what you cut and with which machine, and your company details. You can leave the company details empty; anything missing is asked for on the first document with a title block. **Try a sample job** opens and nests a ready-made job from your trade.

## One job from start to finish

1. **Drop your drawings.** DXF, DWG (beta), SVG, vector PDF and AI, LightBurn (beta). Drag files or a folder onto the window. You can also start from **Add a ready-made shape** (Ctrl+D) or **Import a part list** (Ctrl+L, Excel or CSV).
2. **Confirm the size.** You see the real size of each drawing, the detected unit and the repairs. If it is wrong, one click scales it ×25.4, ×10 or ÷25.4. Scale a PDF by typing a known length.
3. **Sheets and gaps.** Set the sheet size, count, part gap and edge margin in the panel on the right.
4. **Nest** (Ctrl+Enter). The first result appears at once and improves until time is up. **Stop** (Esc) at any moment; the best result stays.
5. **Export** (Ctrl+E). DXF, SVG, 1:1 PDF, reports, labels, cutting list, technical drawings or machine code.

Every part that does not fit shows why, and what to do about it.

## Editing by hand

Drag a part, turn it with **R** and **E**, pin it with **P**. **Keep searching** leaves pinned parts alone and nests the rest again. An edit that fails the check is not accepted.

## Methods

| Cutting | Method | What it does |
|---|---|---|
| Laser, plasma, waterjet, router | Free shape | Parts inside holes, free rotation, irregular remnants, sheets with defects |
| Panel saw | Saw | Every cut goes right across the panel; stage limit and cutting order |
| Band saw, profiles, tubes | Bar | End trim and blade width; small jobs are proven optimal |
| Fabric, leather | Roll and hide | One-way fabric, stripe and plaid matching, folds, quality zones |

## Orders, stock, remnants

- **Orders** (Alt+2): customer, due date, quantities. Create an order from drawings or Excel.
- **Stock** (Alt+3): sheet, grade, heat number, rack, cost. A nesting can take sheets from stock and uses remnants first.
- **Release** (Ctrl+R): sends the nesting to cutting and reserves the sheet. A released sheet never changes.
- **Cut**: stock goes down, the order moves on and the remnant enters stock with its own number. This can be undone.
- **Library** (Alt+4): parts with revisions. When a revision changes, affected nestings are marked.

## Toolpaths and machine code

> **The posts have not been tried on a real machine.** Try your first code with a dry run, then with a small part.

1. **Settings → Toolpath and G-code**: leads, order, micro-joints, common-line cutting, post.
2. **Settings → Machine and time**: speed, pierce time and kerf by material and thickness. SheetCam, Fusion and QtPlasmaC tables can be imported.
3. Press **K** in the nesting to play the path on the sheet; problems are listed one by one.
4. **Ctrl+G** writes the code. It is first read back and compared with the path; if they differ, no file is written.

Bundled posts: LinuxCNC / QtPlasmaC, GRBL 1.1, Hypertherm EDGE Connect, generic ISO. You can copy and edit one; it is a small JavaScript file.

## Sending to machines and partners

> **The app only carries files; it never starts a machine.** The FluidNC, grblHAL, Duet, MASSO and network printer connections have not been tried on real devices; check the first file on the machine.

1. Open your machine on the **Machines** page (**Alt+5**). Choose whether it takes DXF or code, the route and the file name rule, then press **Test the connection**.
2. In the nesting press **Ctrl+Shift+E** to send. A sheet that is not released is released first; the file sent is kept with its number and revision.
3. The **Sent files** tab shows what went where and when. "Sent" does not mean cut.

| Route | For |
|---|---|
| Folder or network share | NAS, CypCut / HypCut computer, plasma control, USB stick |
| FTP, FTPS, SFTP | Controls with a file server, a partner elsewhere |
| FluidNC, grblHAL, Duet, MASSO Link | Small CNC machines and routers |
| Network printer | Zebra-compatible label printer (ZPL, 9100) |

- A file is written under a temporary name, read back and compared, and only then gets its real name. If the connection drops, no half program is left on the machine.
- Small machines whose controller cannot rename files are written directly; if a file is left unfinished, the Sent files tab says so.
- If another file has the same name, the app does not overwrite it but asks you. It never deletes an older revision on the machine; it warns you so that the operator can.
- If the target is off, the file waits and is tried again. Nothing is sent while the app is closed; it goes on when you open it.
- Windows 11 may refuse an old NAS without a password or signing. Turn on password sign-in on the NAS or use FTP; do not lower the security of Windows.

**Production package for a partner:** one ZIP with DXF, production sheets and, if you like, part drawings, labels and code. Your partner opens `OPEN-THIS-FIRST.html` in a browser and installs nothing. Put the package in a folder, on a server or in an e-mail draft. Import your partner's "received" file with **Sent files → Open a reply file**. Prices never go in; customer names only if you turn them on.

## Shop floor: board, phone and TV

> **This screen keeps records; it does not start or stop a machine.** Press "Started" when cutting begins; loading the sheet is calculated separately.

1. The **Shop floor** page (**Alt+6**) lists released sheets machine by machine. Click a job to see its picture, its parts and the machine that will cut it; change the order and the machine there.
2. Press **Started** when cutting begins, **Stopped** with a reason when it stops, **Finished** at the end. When you finish, enter where the remnant goes; the sheet leaves stock and the remnant enters it with its own number.
3. Enter spoiled pieces with **Scrap part**. They go back to what the order and the project still need.

**Phone, tablet, TV.** On the **Devices** tab turn on the shop floor screen, press **Add device** and scan the code with the phone's camera. Approve it if the device shows the same four-digit number as the computer. A *viewer* only sees the board, an *operator* records cutting. You can remove a device at any time.

- There is no app to install. The device and the computer must be on the same local network, and SmartNestPro must stay open.
- If Windows asks about network access, choose **Private networks** and allow it. If you cancel, Windows blocks the connection; you can allow it later in the Windows Firewall settings.
- The phone first says that the connection is not private: no authority issues certificates for local addresses, so your computer makes its own. Continue, or install the certificate to remove the warning; the steps are in the Add device window.
- On a TV open the page and press **Wall view**. For a screen attached to the computer, the same button is on the Board.
- If the connection drops, the screen says "unknown", not that the machine stopped.
- The screen was tested in a browser at phone and tablet sizes; it has not been tried on a real iPhone, iPad, Android device or TV yet.

**Correct the time estimate.** After at least three measured cuts of the same material and thickness on a machine, the **Report** tab suggests a correction factor. Press **Apply** and later times and quotes use it. If Started or Finished was pressed late, clear the time box in that window and the cut is not used as a measurement. When the time is far shorter than the estimate the box starts cleared, and the phone asks.

The **report** shows cutting and stopped time, actual ÷ estimated, scrap and the main reason for stops. Enter shift hours to see OEE as well. Cutting records can be saved as Excel or CSV. Who made an entry is not stored; records are kept for 24 months, and you can change that.

**Which machine should cut it?** **Compare machines** in the cost window shows the time and cost of the same job on each machine, side by side.

## Reading the machine's status

> **The app only reads; it does not start or stop a machine or change its settings.** The MTConnect route was tried with the open-source agent. The other routes were written from the source code and documentation of the devices and have not been tried on real ones yet.

1. Open your machine on the **Machines** page. Under **Read status** choose where to read from, enter the address and press **Test**; what was read appears at once.
2. The board, phones and the TV show whether the machine is running, waiting, idle or in fault.
3. If you like, turn on **Record cutting by itself**. When the name of the program running on the machine is exactly the file you sent, the app records the start, the stops and the finish.

| Read from | What it needs | What it tells |
|---|---|---|
| MTConnect agent | Address and port, from the machine builder or your service partner | State, program, line, finish |
| FluidNC | Telnet and the web port turned on | State, program, percentage, finish |
| Duet (RepRapFirmware 3) | Address of its web page, and the password if there is one | State, program, percentage, finish |
| MASSO | MASSO Link running on this computer | State, program, percentage, finish |
| LinuxCNC | `linuxcncrsh` running | State, program, line; you confirm the finish |
| Shelly power meter | A meter on the machine's supply | Running or idle, electricity; it cannot know which sheet |

- **When is "Cut" recorded by itself?** Only if the program name matches exactly, the file ran to its end and there is no remnant to keep. Otherwise the board asks "Is this sheet finished?".
- **If the connection drops** the board says "unknown". It does not say "stopped" and does not finish the cut. If the start or end of a cut was not seen, its time is not used as a measurement.
- **The status of grblHAL and other GRBL boards is not read.** On grblHAL merely connecting for this (Telnet, WebSocket) ends a running job. Sending files uses a different route. Boards connected by USB are not read either.
- **For a machine whose status cannot be read** (CypCut / HypCut lasers, many plasma tables, grblHAL) use a Shelly power meter. Have an electrician fit it. For "Power that counts as running" enter a value between what the machine draws when idle and when cutting.
- **Take care with LinuxCNC:** the `linuxcncrsh` port also lets anyone who connects control the machine. Change its passwords and let the firewall accept only this computer.
- **Electricity.** If a Shelly measures the machine's supply, the electricity of every cut is recorded. After at least three measured cuts the **Report** suggests correcting the power in the cost settings.
- Status is read only while the app is open.

## ERP connection

> **Trial first.** A new connection writes nothing to the ERP; **Results sent** shows what it would write. Check that for the first few jobs, then turn on "Write results to the ERP".

Orders come from the ERP; good and scrapped quantities, sheets used, remnants and time go back. **Alt+7** opens the **ERP** page.

| Connection | In | Out |
|---|---|---|
| File folder | JSON, XML, CSV, Excel | JSON, XML or CSV, nesting report |
| Local API | Messages sent by your script | Messages read by your script |
| Odoo 19 and later | Manufacturing orders, drawings, sheet stock | Produced quantity, material used, note and report |
| ERPNext | Work orders, bills of materials, drawings, sheet stock | Manufacture entry with real consumption, job card, report |
| Fulcrum | Jobs waiting to be cut, drawings, sheet stock | Nest, cut, time, remnants |

1. Press **Add connection** and choose the kind. Enter the address and the key of your ERP yourself; the key is kept in the password vault of the operating system. **Test the connection** tells you how many open orders it sees.
2. On the **Material mapping** tab explain each material code of the ERP once: which material, grade, thickness and sheet size. The app fills in a guess; check it and save.
3. Orders appear on the **Orders** page with an "ERP" label. For a line without a drawing, choose a part from the library. Then work as usual: nest, release, cut.
4. **Results sent** lists the message of each sheet and what was done in the ERP. If one was not sent, the reason is next to it; **Try again** does not create the same record twice.

- **Every field has one owner.** Orders, quantities, due dates and stock counts belong to the ERP and are not edited here. Drawings, nestings and measured consumption belong to the app.
- **An order changed in the ERP** shows up as a warning. The nesting never changes by itself.
- **If you undo "Cut"**, the record in the ERP is undone too. If the ERP has already made it final, the app leaves it alone and tells you what to correct by hand. To guard against a wrong click, set **Wait after a cut**.
- **For an ERP without an API** a file folder is enough. Fields and examples: [exchange format](EXCHANGE.md).
- The exchange runs only while the app is open; whatever piles up is sent when you open it.
- **How it was tested:** Odoo 19 and ERPNext 16 with real, empty installations; job cards in ERPNext and Fulcrum only against a simulation. An untested connection carries the label "untried" in the app.

## Costs and quotes

**Ctrl+Q**: material, time, remnant credit, labour, extra operations, overhead, profit and tax. Hover over an amount to see how it was calculated. The **Quotation** tab produces a numbered PDF. Times are estimates that depend on your machine speeds.

## Files and backups

- A project is one `.snest` file and carries its drawings inside.
- Settings, stock and orders are in this folder. To back them up, close the app and copy the folder.

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\org.smartnestpro.app` |
| macOS | `~/Library/Application Support/org.smartnestpro.app` |
| Linux | `~/.local/share/org.smartnestpro.app` |

If the app closes unexpectedly, unsaved work is offered back at the next start.

## Updates

**Settings → About** shows the version and **Check now**. With your permission the app asks GitHub for the latest version at startup. On Windows a new version is downloaded, verified and installed from inside the app; on macOS and Linux the download page opens. Your settings and records are kept.

## Command line

```
snp parts/ --plate 3000x1500x2 --gap 5 --edge 10 --time 30 --output nesting.dxf
```

`snp --help` lists every option. The exit code is 2 when some parts do not fit.

## Shortcuts

**Ctrl+K** searches all commands and shows their shortcuts. On macOS use ⌘ instead of Ctrl.

## Common questions

**A DWG does not open.** Save it as DXF and try again; DWG support is in beta.
**A drawing gives no parts.** Its cut line is not closed. Look for open ends in the drawing details and choose **Close**.
**Text does not become a cut line.** TEXT objects in DXF are not converted. Turn text into curves in your drawing program.
**The window is empty on Linux.** Start the app with the environment variable `WEBKIT_DISABLE_DMABUF_RENDERER=1`.
