// Atölye ekranı: telefonda kesim kaydı, tablette ve televizyonda pano. Eski atölye tabletlerinde de
// açılsın diye 2017 düzeyinde JavaScript; kitaplık yok. Gelen yazı yalnız metin olarak konur.
"use strict";
(function () {
  var TEXT = {
    tr: {
      title: "Atölye ekranı", code: "Bilgisayardaki kod", name: "Bu cihazın adı", nameHint: "Örnek: Lazer tableti", connect: "Bağlan",
      codeHelp: "Bilgisayarda SmartNestPro'yu aç; Atölye sayfasında Cihazlar bölümünden Cihaz ekle'yi seç.",
      badCode: "Kod yanlış veya süresi dolmuş. Bilgisayardan yeni kod al.", compare: "Bilgisayarda aynı numara görünüyorsa onayla.", waiting: "Onay bekleniyor…",
      no: "Bilgisayardan reddedildi.", gone: "Süre doldu. Yeniden dene.", retry: "Yeniden dene", noNet: "Bilgisayara ulaşılamıyor. Aynı ağda olduğundan ve SmartNestPro'nun açık olduğundan emin ol.",
      work: "Kesim", board: "Pano", tv: "Duvar ekranı", lang: "Dil", leave: "Bağlantıyı kaldır", leaveAsk: "Bu cihazın anahtarı silinir. Yeniden bağlanmak için bilgisayardan kod gerekir.", cancel: "Vazgeç", close: "Kapat", more: "Seçenekler",
      lost: "Bağlantı yok. Makinelerin durumu bilinmiyor; son bilgi {0}.", unknown: "Bilinmiyor",
      machine: "Makine", go: "Kesiliyor", halt: "Durdu", idle: "Boşta", next: "Sıradaki iş", chosen: "Seçilen iş", none: "Bu makinenin sırasında iş yok.", noMachine: "Makine yok.",
      start: "Kesime başladım", startNote: "Bu düğme yalnız kayıt tutar. Makineyi kendi panelinden sen başlatırsın.", stop: "Durdu", resume: "Devam ediyor", done: "Bitti", scrap: "Bozuk parça", drop: "Yanlış işi başlattım",
      dropAsk: "{0} için başlangıç silinir ve iş sıraya döner.", dropDo: "Başlangıcı sil", plate: "Plaka", material: "Malzeme", size: "Ölçü", parts: "Parça", pieces: "{0} adet", due: "Termin", project: "Proje", order: "Sipariş",
      elapsed: "Geçen", left: "Kalan", end: "Bitiş", estimate: "Tahmini süre", over: "tahminden uzun", noTime: "süre bilinmiyor", queue: "Sıradakiler", moreQueue: "ve {0} iş daha", recent: "Bugün bitenler",
      why: "Neden durdu?", whyChange: "Nedeni değiştir", note: "Not (isteğe bağlı)", save: "Kaydet", which: "Hangi parça, kaç adet?", whyScrap: "Neden bozuldu?", scrapNote: "Bozulan adet siparişte yeniden kesileceklere eklenir.",
      doneTitle: "{0} bitti mi?", rests: "Kalan parçayı sakla", restHint: "İşaretlediğin artık stoğa girer.", noRests: "Bu plakadan saklanacak artık çıkmıyor.", location: "Konum", shelf: "Raf", doneDo: "Bitti, kaydet",
      real: "Kesim bu kadar sürdü mü?", realText: "Kayıtta {0} geçmiş, tahmin {1} idi.", realYes: "Evet, süre doğru", realNo: "Hayır, düğmeye geç basıldı",
      stored: "Stoğa girdi: {0}", unsure: "Bitti demek unutulmuş olabilir.", queued: "{0} iş sırada", free: "Boşalır: {0}", today: "Bugün {0} plaka",
      risk: "Termini riskte", late: "Gecikti", slow: "Yetişmiyor", dueToday: "Bugün", percent: "%{0}", unplanned: "{0} adet plakada yok", rest: "{0} adet kaldı", noRisk: "Termini riskte olan sipariş yok.", picture: "Plakanın resmi", noPicture: "Bu plakanın resmi saklanmamış.",
      g_running: "Makine çalışıyor", g_paused: "Makine bekliyor", g_idle: "Makine boşta", g_fault: "Makine arızada", g_unknown: "Makinenin durumu bilinmiyor", lastRead: "son okuma {0}", row: "satır {0}", power: "Elektrik {0}",
      q_halted: "Makine {0} saatinde durdu. Bu plaka bitti mi?", q_ended: "Program {0} saatinde sonuna kadar gitti. Kaydetmek için Bitti'ye bas.", q_start: "Makine {0} kesiyor ama kaydı açılmadı.", q_open: "Kaydı aç", q_other: "Makinede {0} çalışıyor; kayıttaki plaka bu değil.", q_busy: "Makine çalışıyor ama kesim kaydı yok.", q_unknown: "Makinede {0} çalışıyor; bekleyen plakalardan biriyle eşleşmedi.", q_quiet: "Kayıt sürüyor ama makine bir dakikadan uzun süredir boşta.",
      signal: "Makineden görülen duruş", partial: "Kesimin başı veya sonu makineden görülmedi; süresi ölçü sayılmayacak.",
      viewer: "Bu cihaz yalnız izleyebilir.", failed: "Kaydedilemedi.", h: "sa", m: "dk", s: "sn",
      material_: "Malzeme bekleniyor", load: "Yükleme, boşaltma", wear: "Nozul veya takım değişimi", gas: "Gaz, hava", collision: "Çarpma, kalkan parça", program: "Program veya çizim sorunu", fault: "Arıza", "break": "Mola, vardiya sonu", other: "Diğer",
      s_quality: "Kesim kalitesi", s_collision: "Çarpma", s_size: "Ölçü hatası", s_material: "Malzeme kusuru", s_other: "Diğer"
    },
    en: {
      title: "Shop floor screen", code: "Code shown on the computer", name: "Name of this device", nameHint: "Example: Laser tablet", connect: "Connect",
      codeHelp: "Open SmartNestPro on the computer, go to Shop floor, Devices, and choose Add device.",
      badCode: "The code is wrong or has expired. Get a new one on the computer.", compare: "Approve on the computer if it shows the same number.", waiting: "Waiting for approval…",
      no: "Declined on the computer.", gone: "Time ran out. Try again.", retry: "Try again", noNet: "Cannot reach the computer. Check that both are on the same network and that SmartNestPro is open.",
      work: "Cutting", board: "Board", tv: "Wall screen", lang: "Language", leave: "Disconnect", leaveAsk: "The key on this device is deleted. You will need a code from the computer to connect again.", cancel: "Cancel", close: "Close", more: "Options",
      lost: "No connection. The state of the machines is unknown; last update {0}.", unknown: "Unknown",
      machine: "Machine", go: "Cutting", halt: "Stopped", idle: "Idle", next: "Next job", chosen: "Selected job", none: "No jobs are waiting for this machine.", noMachine: "No machines.",
      start: "I started cutting", startNote: "This only keeps a record. You start the machine yourself at its own panel.", stop: "It stopped", resume: "It is running again", done: "Finished", scrap: "Scrap part", drop: "I started the wrong job",
      dropAsk: "The start of {0} is deleted and the job goes back to the queue.", dropDo: "Delete the start", plate: "Sheet", material: "Material", size: "Size", parts: "Parts", pieces: "{0} pcs", due: "Due", project: "Project", order: "Order",
      elapsed: "Elapsed", left: "Left", end: "Ends", estimate: "Estimated time", over: "longer than estimated", noTime: "time not known", queue: "Up next", moreQueue: "and {0} more", recent: "Finished today",
      why: "Why did it stop?", whyChange: "Change the reason", note: "Note (optional)", save: "Save", which: "Which part, how many?", whyScrap: "What went wrong?", scrapNote: "Scrapped pieces are added back to what the order still needs.",
      doneTitle: "Is {0} finished?", rests: "Keep the remnant", restHint: "Remnants you tick go into stock.", noRests: "This sheet leaves no remnant worth keeping.", location: "Location", shelf: "Shelf", doneDo: "Finished, save",
      real: "Did cutting really take this long?", realText: "{0} passed on record; the estimate was {1}.", realYes: "Yes, the time is right", realNo: "No, the button was pressed late",
      stored: "Added to stock: {0}", unsure: "Someone may have forgotten to finish it.", queued: "{0} jobs waiting", queued1: "1 job waiting", free: "Free at {0}", today: "{0} sheets today", today1: "1 sheet today",
      risk: "Orders at risk", late: "Late", slow: "Will miss", dueToday: "Today", percent: "{0}%", unplanned: "{0} pcs not on a sheet", rest: "{0} pcs left", noRisk: "No orders are at risk.", picture: "Picture of the sheet", noPicture: "There is no stored picture of this sheet.",
      g_running: "Machine running", g_paused: "Machine waiting", g_idle: "Machine idle", g_fault: "Machine fault", g_unknown: "Machine state unknown", lastRead: "last read {0}", row: "line {0}", power: "Electricity {0}",
      q_halted: "The machine stopped at {0}. Is this sheet finished?", q_ended: "The program ran to its end at {0}. Press Finished to save it.", q_start: "The machine is cutting {0}, but no record was opened.", q_open: "Open the record", q_other: "The machine is running {0}; that is not the sheet on record.", q_busy: "The machine is running, but no cut is recorded.", q_unknown: "The machine is running {0}; it matches none of the waiting sheets.", q_quiet: "The record is still open, but the machine has been idle for more than a minute.",
      signal: "Stop seen on the machine", partial: "The start or end of this cut was not seen on the machine; its time will not be counted.",
      viewer: "This device can only watch.", failed: "Could not save.", h: "h", m: "min", s: "s",
      material_: "Waiting for material", load: "Loading, unloading", wear: "Nozzle or tool change", gas: "Gas, air", collision: "Collision, tipped part", program: "Program or drawing problem", fault: "Machine fault", "break": "Break, end of shift", other: "Other",
      s_quality: "Cut quality", s_collision: "Collision", s_size: "Wrong size", s_material: "Material defect", s_other: "Other"
    },
    de: {
      title: "Werkstattbildschirm", code: "Code vom Rechner", name: "Name dieses Geräts", nameHint: "Beispiel: Laser-Tablet", connect: "Verbinden",
      codeHelp: "Öffnen Sie SmartNestPro am Rechner und wählen Sie auf der Seite Werkstatt unter Geräte Gerät hinzufügen.",
      badCode: "Der Code ist falsch oder abgelaufen. Holen Sie am Rechner einen neuen.", compare: "Bestätigen Sie am Rechner, wenn dort dieselbe Nummer steht.", waiting: "Warten auf Bestätigung…",
      no: "Am Rechner abgelehnt.", gone: "Zeit abgelaufen. Versuchen Sie es erneut.", retry: "Erneut versuchen", noNet: "Der Rechner ist nicht erreichbar. Prüfen Sie, ob beide im selben Netz sind und SmartNestPro geöffnet ist.",
      work: "Zuschnitt", board: "Tafel", tv: "Wandanzeige", lang: "Sprache", leave: "Verbindung trennen", leaveAsk: "Der Schlüssel dieses Geräts wird gelöscht. Zum erneuten Verbinden brauchen Sie einen Code vom Rechner.", cancel: "Abbrechen", close: "Schließen", more: "Optionen",
      lost: "Keine Verbindung. Der Zustand der Maschinen ist unbekannt; letzter Stand {0}.", unknown: "Unbekannt",
      machine: "Maschine", go: "Schneidet", halt: "Steht", idle: "Frei", next: "Nächster Auftrag", chosen: "Gewählter Auftrag", none: "Für diese Maschine wartet nichts.", noMachine: "Keine Maschinen.",
      start: "Zuschnitt begonnen", startNote: "Das ist nur ein Eintrag. Die Maschine starten Sie selbst an ihrer Bedientafel.", stop: "Steht jetzt", resume: "Läuft wieder", done: "Fertig", scrap: "Ausschuss", drop: "Falschen Auftrag begonnen",
      dropAsk: "Der Start von {0} wird gelöscht, der Auftrag kommt zurück in die Reihe.", dropDo: "Start löschen", plate: "Platte", material: "Material", size: "Maß", parts: "Teile", pieces: "{0} Stück", due: "Termin", project: "Projekt", order: "Auftrag",
      elapsed: "Vergangen", left: "Rest", end: "Ende", estimate: "Geschätzte Zeit", over: "länger als geschätzt", noTime: "Zeit unbekannt", queue: "Danach", moreQueue: "und {0} weitere", recent: "Heute fertig",
      why: "Warum steht sie?", whyChange: "Grund ändern", note: "Notiz (freiwillig)", save: "Speichern", which: "Welches Teil, wie viele?", whyScrap: "Was ist schiefgegangen?", scrapNote: "Ausschuss wird im Auftrag wieder als offen gezählt.",
      doneTitle: "Ist {0} fertig?", rests: "Reststück aufheben", restHint: "Angekreuzte Reststücke kommen ins Lager.", noRests: "Von dieser Platte bleibt kein brauchbares Reststück.", location: "Ort", shelf: "Regal", doneDo: "Fertig, speichern",
      real: "Hat der Zuschnitt wirklich so lange gedauert?", realText: "Laut Aufzeichnung {0}, geschätzt waren {1}.", realYes: "Ja, die Zeit stimmt", realNo: "Nein, die Taste wurde zu spät gedrückt",
      stored: "Ins Lager gebucht: {0}", unsure: "Vielleicht wurde das Beenden vergessen.", queued: "{0} Aufträge warten", queued1: "1 Auftrag wartet", free: "Frei ab {0}", today: "Heute {0} Platten", today1: "Heute 1 Platte",
      risk: "Termin gefährdet", late: "Überfällig", slow: "Wird knapp", dueToday: "Heute", percent: "{0}\u00a0%", unplanned: "{0} Stück ohne Platte", rest: "{0} Stück offen", noRisk: "Kein Termin ist gefährdet.", picture: "Bild der Platte", noPicture: "Von dieser Platte ist kein Bild gespeichert.",
      g_running: "Maschine läuft", g_paused: "Maschine wartet", g_idle: "Maschine im Leerlauf", g_fault: "Maschine gestört", g_unknown: "Zustand der Maschine unbekannt", lastRead: "zuletzt gelesen {0}", row: "Zeile {0}", power: "Strom {0}",
      q_halted: "Die Maschine blieb um {0} stehen. Ist diese Platte fertig?", q_ended: "Das Programm lief um {0} bis zum Ende. Drücken Sie Fertig, um es zu speichern.", q_start: "Die Maschine schneidet {0}, aber es gibt keinen Eintrag.", q_open: "Eintrag anlegen", q_other: "Auf der Maschine läuft {0}; das ist nicht die eingetragene Platte.", q_busy: "Die Maschine läuft, aber kein Zuschnitt ist eingetragen.", q_unknown: "Auf der Maschine läuft {0}; das passt zu keiner wartenden Platte.", q_quiet: "Der Eintrag läuft noch, aber die Maschine ist seit über einer Minute im Leerlauf.",
      signal: "An der Maschine gesehener Stillstand", partial: "Beginn oder Ende dieses Zuschnitts wurde an der Maschine nicht gesehen; seine Zeit wird nicht gezählt.",
      viewer: "Dieses Gerät darf nur zusehen.", failed: "Speichern nicht möglich.", h: "Std.", m: "Min.", s: "s",
      material_: "Warten auf Material", load: "Be- und Entladen", wear: "Düse oder Werkzeug wechseln", gas: "Gas, Luft", collision: "Kollision, hochstehendes Teil", program: "Problem mit Programm oder Zeichnung", fault: "Störung", "break": "Pause, Schichtende", other: "Sonstiges",
      s_quality: "Schnittqualität", s_collision: "Kollision", s_size: "Maßfehler", s_material: "Materialfehler", s_other: "Sonstiges"
    }
  };
  var STOPS = ["material", "load", "wear", "gas", "collision", "program", "fault", "break", "other"];
  var SCRAPS = ["quality", "collision", "size", "material", "other"];
  var EVERY = 3000, LOST = 12000;

  // Eski tarayıcılarda ve gizli sekmede depo kapalı olabilir.
  function keep(k, v) { try { if (v === undefined) return localStorage.getItem(k); localStorage.setItem(k, v); } catch (e) { return null; } }
  var lang = keep("dil") || (navigator.language || "en").slice(0, 2).toLowerCase();
  if (!TEXT[lang]) lang = "en";
  /** Sayı 1 ise tekil metin (`queued1` gibi) varsa o kullanılır. */
  function t(k, v) { var s = v === 1 && TEXT[lang][k + "1"] || TEXT[lang][k]; if (s === undefined) s = k; return v === undefined ? s : s.replace("{0}", v); }
  function stopName(r) { return t(r === "material" ? "material_" : r); }

  /** Öğe kurar; çocuklar yalnız öğe veya metindir, HTML olarak okunmaz. */
  function h(tag, props) {
    var e = document.createElement(tag), k, i;
    for (k in props || {}) {
      if (props[k] === undefined || props[k] === null || props[k] === false) continue;
      if (k.slice(0, 2) === "on") e.addEventListener(k.slice(2), props[k]);
      else if (k === "value" || k === "checked" || k === "disabled") e[k] = props[k];
      else e.setAttribute(k === "cls" ? "class" : k, props[k]);
    }
    for (i = 2; i < arguments.length; i++) add(e, arguments[i]);
    return e;
  }
  function add(e, c) {
    if (c === null || c === undefined || c === false) return;
    if (Array.isArray(c)) c.forEach(function (x) { add(e, x); });
    else e.appendChild(typeof c === "object" ? c : document.createTextNode(String(c)));
  }

  var app = document.getElementById("app");
  // state: sunucunun son yanıtı; got: geldiği an (bu cihazın saati, yalnız fark için).
  var state = null, got = 0, view = keep("sayfa") || "work", machine = Number(keep("makine")) || 0, chosen = 0, dialog = null, message = "", said = 0, timer = 0, paired = true;
  var tv = location.hash === "#tv";

  function call(method, path, body) {
    return new Promise(function (resolve, reject) {
      var x = new XMLHttpRequest();
      x.open(method, path);
      x.timeout = 8000;
      x.setRequestHeader("X-Snp", lang);
      if (body) x.setRequestHeader("Content-Type", "application/json");
      x.onload = function () { var v = {}; try { v = JSON.parse(x.responseText); } catch (e) { /* boş yanıt */ } resolve({ status: x.status, body: v }); };
      x.onerror = x.ontimeout = function () { reject(new Error("net")); };
      x.send(body ? JSON.stringify(body) : null);
    });
  }

  // ---- süre ve ölçü
  function clock(unix) {
    var d = new Date((unix + (state ? state.floor.offset : 0)) * 1000);
    return ("0" + d.getUTCHours()).slice(-2) + ":" + ("0" + d.getUTCMinutes()).slice(-2);
  }
  /** Bugün değilse günü de yazar. */
  function when(unix) {
    var f = state.floor, day = function (u) { return Math.floor((u + f.offset) / 86400); };
    var d = new Date((unix + f.offset) * 1000), days = day(unix) - day(now());
    return (days === 0 ? "" : d.toLocaleDateString(lang === "en" ? "en-GB" : lang, { day: "numeric", month: "short", timeZone: "UTC" }) + " ") + clock(unix);
  }
  function span(sec) {
    sec = Math.max(0, Math.round(sec));
    if (sec < 60) return sec + " " + t("s");
    var m = Math.round(sec / 60);
    return m < 60 ? m + " " + t("m") : Math.floor(m / 60) + " " + t("h") + (m % 60 ? " " + (m % 60) + " " + t("m") : "");
  }
  function date(iso) { var d = new Date(iso + "T00:00:00Z"); return isNaN(d) ? iso : d.toLocaleDateString(lang === "en" ? "en-GB" : lang, { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }); }
  function num(v, digits) { return Number(v.toFixed(digits)).toLocaleString(lang); }
  function size(w, l) { return state.floor.unit === "inch" ? num(w / 25.4, 1) + " × " + num(l / 25.4, 1) + " in" : num(w, 0) + " × " + num(l, 0) + " mm"; }
  function thick(v) { return state.floor.unit === "inch" ? num(v / 25.4, 3) + " in" : num(v, 2) + " mm"; }
  function now() { return state.floor.at + (Date.now() - got) / 1000; }
  function lost() { return !state || Date.now() - got > LOST; }
  function worked(run) { return run.work + (run.state === "running" ? now() - state.floor.at : 0); }

  // Sayfa yalnız kayıt değişince yeniden kurulur; arada akan süreler yerinde yenilenir. Yoksa
  // parmak düğmenin üstündeyken düğme değişir ve dokunuş kaybolur.
  var live = [], drawn = "";
  function flow(e, f) { var u = function () { var v = f(); if (e.textContent !== v) e.textContent = v; }; u(); live.push(u); return e; }
  var FLOWS = { at: 1, work: 1, end: 1, free: 1, seconds: 1, percent: 1, line: 1, watts: 1, energy: 1, error: 1, meter_error: 1 };
  function shape() { return lost() + lang + tv + JSON.stringify(state, function (k, v) { return FLOWS[k] ? undefined : v; }); }
  function tick() { if (!state || dialog) return; if (message && Date.now() - said > 12000) { message = ""; draw(); return; } if (shape() !== drawn) draw(); else live.forEach(function (u) { u(); }); }
  /** Makinenin son durumu; çizimden sonra gelen yanıt da görünür. */
  function latest(m) { return state.floor.machines.filter(function (x) { return x.id === m.id; })[0] || m; }
  function title(m) { return m.name || t("machine") + " " + m.id; }

  // ---- eşleştirme
  function pairing(error) {
    paired = false; state = null; dialog = null; stopTimer();
    var hash = /#e=([0-9A-Za-z-]+)/.exec(location.hash);
    var code = h("input", { cls: "code", id: "code", value: hash ? hash[1] : "", autocomplete: "off", autocapitalize: "characters", spellcheck: "false", maxlength: "12" });
    var name = h("input", { id: "name", value: keep("ad") || "", placeholder: t("nameHint"), maxlength: "40", autocomplete: "off" });
    var send = h("button", { cls: "main", type: "submit" }, t("connect"));
    var says = h("p", { cls: "bad", role: "alert" }, error || "");
    var form = h("form", { cls: "stack" }, h("label", {}, h("span", {}, t("code")), code), h("label", {}, h("span", {}, t("name")), name), send, says, h("p", { cls: "small" }, t("codeHelp")));
    form.addEventListener("submit", function (e) {
      e.preventDefault();
      keep("ad", name.value.trim());
      send.disabled = true;
      call("POST", "/api/pair", { code: code.value, name: name.value.trim() }).then(function (r) {
        if (r.status !== 200) { send.disabled = false; says.textContent = t("badCode"); return; }
        // Kod adres çubuğunda ve geçmişte kalmasın.
        history.replaceState(null, "", "/");
        waitFor(r.body.ask, r.body.number);
      }, function () { send.disabled = false; says.textContent = t("noNet"); });
    });
    show(h("div", { cls: "pair stack" }, h("div", { cls: "row" }, h("img", { src: "/icon.svg", alt: "" }), h("h1", { cls: "grow" }, t("title")), languages()), form));
    if (!code.value) code.focus();
  }

  function waitFor(ask, number) {
    show(h("div", { cls: "pair stack", role: "status" }, h("h1", {}, t("waiting")), h("p", { cls: "big num" }, number), h("p", {}, t("compare"))));
    var step = function () {
      call("POST", "/api/wait", { ask: ask }).then(function (r) {
        var s = r.body.state;
        if (s === "yes") { paired = true; load(); } else if (s === "wait") setTimeout(step, 1500); else pairing(t(s === "no" ? "no" : "gone"));
      }, function () { setTimeout(step, 3000); });
    };
    setTimeout(step, 1500);
  }

  function languages() {
    var s = h("select", { "aria-label": t("lang"), style: null, cls: "lang" }, ["tr", "en", "de"].map(function (l) { return h("option", { value: l }, { tr: "Türkçe", en: "English", de: "Deutsch" }[l]); }));
    s.value = lang;
    s.addEventListener("change", function () { lang = s.value; keep("dil", lang); dialog = null; if (paired && state) draw(); else pairing(); });
    return s;
  }

  // ---- veri
  function stopTimer() { clearTimeout(timer); timer = 0; }
  function load() {
    stopTimer();
    call("GET", "/api/state").then(function (r) {
      if (r.status === 401) { pairing(); return; }
      if (r.status === 200) take(r.body);
      again();
    }, again);
  }
  function again() { stopTimer(); if (!state) offline(); else tick(); timer = setTimeout(load, EVERY); }
  function take(s) { state = s; got = Date.now(); }
  function offline() { show(h("div", { cls: "pair stack" }, h("h1", {}, t("title")), h("p", { role: "alert" }, t("noNet")), h("button", { onclick: load }, t("retry")))); }

  /** Kaydı gönderir; başarılıysa pencere kapanır. */
  function act(what, body, then) {
    body.what = what;
    busy(true);
    call("POST", "/api/do", body).then(function (r) {
      busy(false);
      if (r.status === 401) { pairing(); return; }
      if (r.status !== 200) { dialog = null; tell(r.body.message || t("failed")); load(); return; }
      take(r.body.now); message = ""; dialog = null;
      draw();
      if (then) then(r.body.made);
    }, function () { busy(false); tell(t("noNet")); });
  }
  /** Yazılanlar kaybolmasın: bağlantı koptuysa pencere açık kalır, ileti onun içinde görünür. */
  function tell(text) {
    message = text; said = Date.now();
    if (!dialog) { draw(); return; }
    var box = dialog.firstChild, says = box.querySelector(".says") || box.insertBefore(h("p", { cls: "says bad", role: "alert" }), box.querySelector("footer"));
    says.textContent = text;
  }
  var held_ = [];
  function busy(on) {
    if (on) held_ = Array.prototype.filter.call(document.querySelectorAll("button"), function (b) { return !b.disabled; });
    held_.forEach(function (b) { b.disabled = on; });
  }

  // ---- ekranlar
  function show(e) { app.textContent = ""; add(app, e); }

  function draw() {
    if (!state) return;
    document.documentElement.lang = lang;
    document.body.className = tv ? "tv" : "";
    if (dialog) return;
    live = []; drawn = shape();
    // Yeniden çizimde sayfa zıplamasın, odak kaybolmasın.
    var y = window.pageYOffset, f = document.activeElement && document.activeElement.id;
    var operator = state.operator && !tv, tab = operator ? view : "board";
    var tabs = tv ? h("h1", { cls: "grow" }, t("title")) : h("nav", { cls: "tabs" }, (operator ? ["work", "board"] : ["board"]).map(function (v) {
      return h("button", { id: "tab-" + v, "aria-current": v === tab ? "page" : null, onclick: function () { view = v; keep("sayfa", v); draw(); window.scrollTo(0, 0); } }, t(v));
    }));
    show([
      h("header", { cls: "top" }, h("img", { src: "/icon.svg", alt: "" }), tabs, tv ? flow(h("span", { cls: "clock num" }), function () { return clock(now()); }) : h("button", { cls: "quiet", id: "more", "aria-label": t("more"), onclick: options }, "•••")),
      lost() ? h("div", { cls: "lost", role: "alert" }, t("lost", when(state.floor.at))) : null,
      message ? h("div", { cls: "lost", role: "alert" }, message) : null,
      h("main", {}, tab === "work" ? work() : board())
    ]);
    if (f && document.getElementById(f)) document.getElementById(f).focus();
    window.scrollTo(0, y);
  }

  function modal(name, body, foot, full) {
    var close = function () { dialog = null; draw(); };
    dialog = h("div", { cls: "veil" }, h("section", { cls: "dialog" + (full ? " full" : ""), role: "dialog", "aria-modal": "true", "aria-label": name },
      h("header", {}, h("h2", { cls: "grow" }, name), h("button", { cls: "quiet", onclick: close }, t("close"))), h("div", {}, body), foot ? h("footer", {}, foot) : null));
    dialog.addEventListener("click", function (e) { if (e.target === dialog) close(); });
    app.appendChild(dialog);
    var first = dialog.querySelector("button"); if (first) first.focus();
  }
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") { if (dialog) { dialog = null; draw(); } else if (tv) wall(false); } });

  function options() {
    modal(t("more"), h("div", { cls: "stack" }, h("p", { cls: "small" }, state.name + (state.operator ? "" : " · " + t("viewer"))), h("label", {}, h("span", {}, t("lang")), languages()),
      h("button", { onclick: function () { dialog = null; wall(true); } }, t("tv")),
      h("button", { onclick: function () {
        modal(t("leave"), h("p", {}, t("leaveAsk")), [h("button", { onclick: function () { dialog = null; draw(); } }, t("cancel")), h("button", { cls: "main", onclick: function () { call("POST", "/api/leave", {}).then(function () { pairing(); }, again); } }, t("leave"))]);
      } }, t("leave"))));
  }

  // Televizyon uykuya geçmesin; izin yoksa sessizce geçilir.
  var lock = null;
  function awake() { try { if (tv && navigator.wakeLock) navigator.wakeLock.request("screen").then(function (l) { lock = l; }, function () {}); } catch (e) { /* desteklenmiyor */ } }
  function wall(on) {
    tv = on;
    history.replaceState(null, "", on ? "/#tv" : "/");
    try {
      if (on && document.documentElement.requestFullscreen) document.documentElement.requestFullscreen().catch(function () {});
      if (!on && document.fullscreenElement) document.exitFullscreen();
    } catch (e) { /* desteklenmiyor */ }
    if (on) awake(); else if (lock) { lock.release(); lock = null; }
    draw();
  }
  document.addEventListener("visibilitychange", function () { if (!document.hidden) { awake(); if (paired) load(); } });
  app.addEventListener("click", function () { if (tv) wall(false); });

  function bar(m, j) {
    if (!j.seconds) return null;
    var fill = h("i"), all = h("div", { role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-label": j.number }, fill);
    var u = function () {
      var n = latest(m).now || j, w = worked(n.run), p = Math.min(1, w / n.seconds);
      all.className = "bar" + (n.run.state === "paused" ? " halt" : w > n.seconds ? " over" : "");
      all.setAttribute("aria-valuenow", Math.floor(p * 100));
      // CSP satır içi stile izin vermez; genişlik betikten verilir.
      fill.style.width = (p * 100).toFixed(1) + "%";
    };
    u(); live.push(u);
    return all;
  }
  /** Satır yalnız noktalardan sonra bölünür; nokta satır başına düşmez. */
  function dots(line) { return line.map(function (x) { return x.replace(/ /g, "\u00a0"); }).join("\u00a0· "); }
  function times(m, j) {
    return function () {
      var n = latest(m).now || j, r = n.run, w = worked(r), line = [t("elapsed") + " " + span(w)];
      if (!n.seconds) line.push(t("noTime")); else if (w > n.seconds) line.push(t("over")); else line.push(t("left") + " " + span(n.seconds - w));
      if (r.end && w <= n.seconds) line.push(t("end") + " " + when(r.end));
      if (r.energy !== null) line.push(t("power", num(r.energy / 1000, 2) + " kWh"));
      return dots(line);
    };
  }
  function held(m, j) { return function () { var s = (latest(m).now || j).run.stop || j.run.stop; return stopName(s.reason) + "\u00a0· " + span(now() - s.started).replace(/ /g, "\u00a0") + (s.note ? "\u00a0· " + s.note : ""); }; }
  function percent(j) { return j.seconds ? t("percent", Math.min(99, Math.floor(worked(j.run) / j.seconds * 100))) : null; }

  function chip(m) {
    if (lost()) return h("span", { cls: "chip" }, t("unknown"));
    // Durumu makineden okunuyorsa "boşta" denmez: kaydı açılmamış bir kesim sürüyor olabilir.
    if (!m.now) return m.signal && m.signal.state !== null ? null : h("span", { cls: "chip" }, t("idle"));
    return m.now.run.state === "paused" ? h("span", { cls: "chip halt" }, t("halt")) : h("span", { cls: "chip go" }, t("go"));
  }

  /** Makinenin kendisinden okunan; kesim kaydından ayrı durur. Okunamıyorsa "durdu" değil "bilinmiyor" yazar. */
  function signal(m, own) {
    var s = m.signal;
    if (!s || lost()) return null;
    var line = function () {
      var n = latest(m).signal || s, all = [];
      if (n.state === "unknown") return n.at === null ? "" : t("lastRead", when(n.at));
      if (n.state && n.since !== null) all.push(span(now() - n.since));
      if (n.program) all.push(n.program);
      if (n.percent !== null) all.push(t("percent", Math.floor(n.percent))); else if (n.line) all.push(t("row", n.line));
      if (n.watts !== null) all.push(n.watts < 1000 ? num(n.watts, 0) + " W" : num(n.watts / 1000, 1) + " kW");
      return dots(all);
    };
    return h("div", { cls: "signal " + (s.state || "unknown") }, h("p", {}, h("i"), s.state ? h("b", {}, t("g_" + s.state)) : null, flow(h("span", { cls: "num" }), line)), s.fault ? h("p", { cls: "bad" }, s.fault) : null, asks(m, own));
  }
  /** Makine ile kayıt uyuşmuyorsa sorulur; kendiliğinden bir şey değiştirilmez. */
  function asks(m, own) {
    var p = m.signal.prompt;
    if (!p) return null;
    var text = p.what === "done" ? t(p.finished ? "q_ended" : "q_halted", when(p.at)) : p.what === "start" ? t("q_start", p.number) : p.what === "other" ? t("q_other", p.number || p.name) : p.what === "busy" ? (p.name ? t("q_unknown", p.name) : t("q_busy")) : t("q_quiet");
    return h("div", { cls: "note", role: "status" }, h("p", {}, text), p.what === "start" && p.program !== own && state.operator && !tv ? h("button", { cls: "main", id: "open-" + m.id, onclick: function () { act("start", { program: p.program, machine: m.id }); } }, t("q_open")) : null);
  }

  function facts(j) {
    var orders = {}, count = 0;
    j.parts.forEach(function (p) { count += p.quantity; if (p.order) orders[p.order] = 1; });
    var rows = [[t("project"), j.project], [t("plate"), j.plate], [t("material"), [j.material, j.grade, thick(j.thickness)].filter(Boolean).join(" · ")], [t("size"), size(j.width, j.height)],
      [t("parts"), t("pieces", count)], [t("order"), Object.keys(orders).join(", ")], [t("due"), j.due ? date(j.due) : ""]];
    if (!j.run) rows.push([t("estimate"), j.seconds ? span(j.seconds) : t("noTime")]);
    return h("dl", { cls: "facts" }, rows.filter(function (r) { return r[1]; }).map(function (r) { return h("div", {}, h("dt", {}, r[0]), h("dd", {}, r[1])); }));
  }

  /** Numaralar plakanın resmindekilerdir. */
  function names(j) {
    return h("ol", { cls: "names" }, j.parts.map(function (p, i) { return h("li", {}, h("b", { cls: "num" }, i + 1), h("span", { cls: "grow" }, p.name, p.code ? h("small", {}, " " + p.code) : null), h("span", { cls: "num" }, t("pieces", p.quantity))); }));
  }

  function picture(j) {
    if (!j.picture) return h("p", { cls: "small" }, t("noPicture"));
    var src = "/api/picture/" + j.program;
    return h("button", { cls: "sheet", id: "picture", "aria-label": t("picture"), onclick: function () { modal(j.number, h("img", { src: src, alt: t("picture") }), null, true); } }, h("img", { src: src, alt: "" }));
  }

  function work() {
    var list = state.floor.machines;
    var m = list.filter(function (x) { return x.id === machine; })[0] || list.filter(function (x) { return x.id === state.floor.active; })[0] || list[0];
    if (!m) return h("p", { cls: "empty" }, t("noMachine"));
    var pick = null;
    if (list.length > 1) {
      pick = h("select", { id: "machine", "aria-label": t("machine") }, list.map(function (x) { return h("option", { value: x.id }, title(x)); }));
      pick.value = m.id;
      pick.addEventListener("change", function () { machine = Number(pick.value); chosen = 0; message = ""; keep("makine", String(machine)); draw(); });
    }
    // Makine sıradakini değil başka birini kesiyorsa o öne gelir.
    var cuts = m.signal && m.signal.prompt && m.signal.prompt.what === "start" ? m.signal.prompt.program : 0, by = function (id) { return m.queue.filter(function (q) { return q.program === id; })[0]; };
    var j = m.now || by(chosen) || by(cuts) || m.queue[0];
    var head = h("div", { cls: "row" }, pick ? h("div", { cls: "grow" }, pick) : h("h1", { cls: "grow cut" }, title(m)), chip(m));
    var seen = signal(m, j && j.program);
    if (!j) return h("div", { cls: "stack" }, head, seen, h("p", { cls: "card empty" }, t("none")), done(m));
    return h("div", { cls: "stack" }, head, seen, h("div", { cls: "work" },
      h("section", { cls: "card stack" }, h("div", {}, m.now ? null : h("p", { cls: "small" }, t(j === m.queue[0] ? "next" : "chosen")), h("h1", { cls: "num" }, j.number)), m.now ? running(m, j) : starting(m, j), picture(j), names(j), facts(j)),
      h("div", { cls: "stack" }, queue(m, j), done(m))));
  }

  function starting(m, j) {
    return h("div", { cls: "stack" }, h("button", { cls: "main", id: "start", disabled: lost(), onclick: function () { act("start", { program: j.program, machine: m.id }, function () { chosen = 0; window.scrollTo(0, 0); }); } }, t("start")), h("p", { cls: "small" }, t("startNote")));
  }

  function running(m, j) {
    // Makine durduğunu kendisi söylediyse kayıt bekler; nedeni henüz yazılmamıştır.
    var r = j.run, off = lost(), still = r.state === "paused";
    return h("div", { cls: "stack" },
      r.stop && !off ? flow(h("p", { cls: "note" }), held(m, j)) : null,
      r.unsure && !r.halted ? h("p", { cls: "note" }, t("unsure")) : null,
      r.partial ? h("p", { cls: "small" }, t("partial")) : null,
      // Bağlantı yokken süre akıyormuş gibi görünmesin.
      off ? null : bar(m, j), off ? null : h("div", { cls: "row" }, j.seconds ? flow(h("b", { cls: "num" }), function () { return percent(latest(m).now || j); }) : null, flow(h("p", { cls: "num grow" }), times(m, j))),
      h("div", { cls: "keys" },
        still ? h("button", { cls: r.stop ? "main" : "", id: "resume", disabled: off, onclick: function () { act("resume", { program: j.program }); } }, t("resume")) : h("button", { id: "stop", disabled: off, onclick: function () { why(j); } }, t("stop")),
        h("button", { cls: r.stop ? "" : "main", id: "done", disabled: off, onclick: function () { finish(j); } }, t("done")),
        h("button", { id: "scrap", disabled: off, onclick: function () { spoil(j); } }, t("scrap")),
        still ? h("button", { id: "why", disabled: off, onclick: function () { why(j); } }, t(r.stop && r.stop.reason !== "signal" ? "whyChange" : "why")) : h("button", { id: "drop", disabled: off, onclick: function () { undo(j); } }, t("drop"))));
  }

  function undo(j) {
    modal(t("drop"), h("p", {}, t("dropAsk", j.number)), [h("button", { onclick: function () { dialog = null; draw(); } }, t("cancel")), h("button", { cls: "main", onclick: function () { act("drop", { program: j.program }); } }, t("dropDo"))]);
  }

  function why(j) {
    var old = j.run.stop, note = h("input", { maxlength: "200", value: old ? old.note : "", autocomplete: "off" });
    modal(t("why"), h("div", { cls: "stack" }, h("div", { cls: "reasons" }, STOPS.map(function (r) {
      return h("button", { "aria-pressed": old && old.reason === r ? "true" : "false", onclick: function () { act("stop", { program: j.program, reason: r, note: note.value }); } }, stopName(r));
    })), h("label", {}, h("span", {}, t("note")), note)));
  }

  function spoil(j) {
    var part = -1, count = 1, reason = "quality";
    var body = h("div", { cls: "stack" }), save = h("button", { cls: "main", disabled: true, onclick: function () { act("scrap", { program: j.program, part: part, quantity: count, reason: reason }); } }, t("save"));
    var paint = function () {
      body.textContent = "";
      add(body, [h("ul", { cls: "list" }, j.parts.map(function (p, i) {
        var line = [h("button", { "aria-pressed": i === part ? "true" : "false", onclick: function () { part = i; count = p.scrap || 1; reason = p.reason || "quality"; paint(); } },
          h("span", { cls: "grow" }, h("b", {}, (i + 1) + ". " + p.name), h("small", {}, [p.code, p.order, t("pieces", p.quantity)].filter(Boolean).join(" · "))), p.scrap ? h("span", { cls: "chip risk" }, p.scrap) : null)];
        if (i === part) line.push(h("div", { cls: "stack", style: null }, h("div", { cls: "count" },
          h("button", { "aria-label": "−", onclick: function () { count = Math.max(p.scrap ? 0 : 1, count - 1); paint(); } }, "−"), h("b", { cls: "num" }, count), h("button", { "aria-label": "+", onclick: function () { count = Math.min(p.quantity, count + 1); paint(); } }, "+")),
          h("p", { cls: "small" }, t("whyScrap")), h("div", { cls: "reasons" }, SCRAPS.map(function (r) { return h("button", { "aria-pressed": r === reason ? "true" : "false", onclick: function () { reason = r; paint(); } }, t("s_" + r)); }))));
        return h("li", {}, line);
      })), h("p", { cls: "small" }, t("scrapNote"))]);
      save.disabled = part < 0;
    };
    paint();
    modal(t("which"), body, save);
  }

  function finish(j) {
    var w = worked(j.run), picks = [], counted = null;
    var body = h("div", { cls: "stack" });
    var send = h("button", { cls: "main", onclick: function () {
      var made = [];
      picks.forEach(function (p, i) { if (p.on.checked) made.push({ index: i, location: p.location.value, shelf: p.shelf.value }); });
      act("done", { program: j.program, remnants: made, counted: counted === null ? !j.run.partial : counted }, function (r) {
        if (r && r.remnants.length) modal(t("stored", "").replace(/[:\s]+$/, ""), h("ul", { cls: "list" }, r.remnants.map(function (s) { return h("li", { cls: "pick" }, h("span", { cls: "grow" }, h("b", {}, s.code), h("small", {}, [s.name, s.location, s.shelf].filter(Boolean).join(" · ")))); })));
      });
    } }, t("doneDo"));
    // Düğmeye geç basılmış olabilir: tahminden çok uzun veya çok kısa süre sorulur.
    if (j.run.partial) add(body, h("p", { cls: "small" }, t("partial")));
    else if (j.seconds && (w > 900 && w > 2 * j.seconds || w < .4 * j.seconds)) {
      send.disabled = true;
      var choice = function (v, k) { var i = h("input", { type: "radio", name: "real" }); i.addEventListener("change", function () { counted = v; send.disabled = false; }); return h("label", { cls: "pick" }, i, h("b", { cls: "grow" }, t(k))); };
      add(body, h("div", { cls: "card" }, h("h2", {}, t("real")), h("p", { cls: "small" }, t("realText", span(w)).replace("{1}", span(j.seconds))), choice(true, "realYes"), choice(false, "realNo")));
    }
    if (j.rests.length) {
      add(body, h("div", {}, h("h2", {}, t("rests")), h("p", { cls: "small" }, t("restHint"))));
      picks = j.rests.map(function (r) {
        var p = { on: h("input", { type: "checkbox" }), location: h("input", { list: "locations", maxlength: "60", autocomplete: "off" }), shelf: h("input", { list: "shelves", maxlength: "60", autocomplete: "off" }) };
        var where = h("div", { cls: "pair-of" }, h("label", {}, h("span", {}, t("location")), p.location), h("label", {}, h("span", {}, t("shelf")), p.shelf));
        where.hidden = true;
        p.on.addEventListener("change", function () { where.hidden = !p.on.checked; });
        add(body, h("div", {}, h("label", { cls: "pick" }, p.on, h("b", { cls: "grow num" }, size(r.width, r.height))), where));
        return p;
      });
      add(body, [options_("locations", state.floor.locations), options_("shelves", state.floor.shelves)]);
    } else add(body, h("p", { cls: "small" }, t("noRests")));
    modal(t("doneTitle", j.number), body, send);
  }
  function options_(id, list) { return h("datalist", { id: id }, list.map(function (v) { return h("option", { value: v }); })); }

  function queue(m, shown) {
    var rest = m.queue.filter(function (q) { return q.program !== shown.program; });
    if (!rest.length) return null;
    return h("section", { cls: "card" }, h("h2", {}, t("queue")), h("ul", { cls: "list" }, rest.map(function (q) {
      return h("li", {}, h("button", { id: "q-" + q.program, disabled: Boolean(m.now), onclick: function () { chosen = q.program; draw(); window.scrollTo(0, 0); } },
        h("span", { cls: "grow" }, h("b", { cls: "num" }, q.number), h("small", {}, [q.material, thick(q.thickness), size(q.width, q.height), q.due ? date(q.due) : ""].filter(Boolean).join(" · "))), h("small", { cls: "num" }, q.seconds ? span(q.seconds) : "")));
    })), m.waiting > m.queue.length ? h("p", { cls: "small" }, t("moreQueue", m.waiting - m.queue.length)) : null);
  }

  function done(m) {
    if (!m.recent.length) return null;
    return h("section", { cls: "card" }, h("h2", {}, t("recent")), h("ul", { cls: "list" }, m.recent.map(function (j) {
      return h("li", {}, h("button", { id: "r-" + j.program, disabled: lost(), onclick: function () { spoil(j); } }, h("span", { cls: "grow" }, h("b", { cls: "num" }, j.number), h("small", {}, clock(j.ended) + " · " + span(j.work))), h("small", {}, t("scrap"))));
    })));
  }

  function board() {
    var f = state.floor, off = lost();
    var cards = f.machines.map(function (m) {
      var j = m.now, r = j && j.run;
      var foot = function () {
        var n = latest(m), line = [t("queued", n.waiting)];
        if (n.waiting && n.free && !off) line.push(t("free", when(n.free)));
        return dots(line.concat(t("today", n.today)));
      };
      return h("section", { cls: "card" }, h("div", { cls: "row" }, h("h2", { cls: "grow cut" }, title(m)), chip(m)), signal(m),
        j ? [h("div", { cls: "row" }, h("span", { cls: "number num grow" }, j.number), off || !j.seconds ? null : flow(h("span", { cls: "pct num" }), function () { return percent(latest(m).now || j); })), h("p", { cls: "cut" }, [j.project, j.material, thick(j.thickness)].filter(Boolean).join(" · ")),
          r.stop && !off ? flow(h("p", { cls: "note" }), held(m, j)) : null, off ? null : bar(m, j), off ? null : flow(h("p", { cls: "num" }), times(m, j)), r.unsure && !r.halted ? h("p", { cls: "small" }, t("unsure")) : null]
          : m.queue[0] ? h("p", { cls: "cut" }, t("next") + ": " + m.queue[0].number) : null,
        flow(h("p", { cls: "small num" }), foot));
    });
    var names = { late: ["late", "risk"], slow: ["slow", "risk"], today: ["dueToday", "soon"], unplanned: ["unplanned", "soon"] };
    var risks = h("section", { cls: "card" }, h("h2", {}, t("risk")), f.risk.length ? h("ul", { cls: "risks" }, f.risk.slice(0, tv ? 8 : 100).map(function (o) {
      return h("li", {}, h("b", { cls: "cut" }, o.order), h("span", { cls: "chip " + names[o.level][1] }, t(names[o.level][0], o.unplanned)), h("span", { cls: "small num" }, date(o.due) + " · " + t("rest", o.left)));
    })) : h("p", { cls: "small" }, t("noRisk")));
    return h("div", { cls: "stack" }, f.machines.length ? h("div", { cls: "board" }, cards) : h("p", { cls: "empty" }, t("noMachine")), risks);
  }

  setInterval(function () { if (paired) tick(); }, 1000);
  document.documentElement.lang = lang;
  document.title = "SmartNestPro · " + t("title");
  if (/#e=/.test(location.hash)) pairing(); else load();
  if (tv) awake();
})();
