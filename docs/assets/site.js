/* shortcut-sheet landing engine.
   Event-driven, like the app it describes: one rAF loop that only runs while
   something is actually moving (scroll settle, a hold in progress), never a
   permanent animation tick. All motion is transform/opacity only. */
(function () {
  "use strict";

  var D = window.SS_DATA;
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  var reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  var DEFAULT_HOLD = 1500;
  var REPO = "https://github.com/its-jani/shortcut-sheet";

  function esc(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }

  /* ---------- keycaps, exactly as src/data/key.rs labels them ---------- */
  function capsHTML(combo) {
    return '<span class="caps">' + D.comboKeys(combo).map(function (t) {
      var label = D.keyLabel(t);
      return '<span class="cap' + (label.length > 1 ? " word" : "") + '">' + esc(label) + "</span>";
    }).join("") + "</span>";
  }

  /* ---------- theme ---------- */
  var themeButtons = $$("[data-set-theme]");
  function setTheme(t) {
    document.documentElement.setAttribute("data-theme", t);
    themeButtons.forEach(function (b) { b.setAttribute("aria-pressed", String(b.getAttribute("data-set-theme") === t)); });
    try { localStorage.setItem("ss-theme", t); } catch (e) { /* private mode */ }
  }
  themeButtons.forEach(function (b) {
    b.addEventListener("click", function () { setTheme(b.getAttribute("data-set-theme")); });
  });
  var savedTheme = null;
  try { savedTheme = localStorage.getItem("ss-theme"); } catch (e) { /* ignore */ }
  setTheme(savedTheme === "light" ? "light" : "dark");

  /* ---------- toasts ---------- */
  var toastsEl = $("#toasts");
  function toast(combo, appName) {
    var t = document.createElement("div");
    t.className = "toast";
    t.innerHTML = '<span class="t-ico"><svg aria-hidden="true"><use href="#i-check"/></svg></span>' +
      capsHTML(combo) + "<span>fired into</span><span class='t-app'>" + esc(appName) + "</span>";
    toastsEl.appendChild(t);
    while (toastsEl.children.length > 3) toastsEl.removeChild(toastsEl.firstChild);
    requestAnimationFrame(function () { t.classList.add("in"); });
    setTimeout(function () {
      t.classList.remove("in");
      setTimeout(function () { if (t.parentNode) t.parentNode.removeChild(t); }, 220);
    }, 2600);
  }

  /* ---------- overlay factory (S01) ---------- */
  function buildOverlay(app, opts) {
    opts = opts || {};
    var root = document.createElement("div");
    root.className = "overlay";
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-label", app.name + " shortcuts");
    var total = app.collections.reduce(function (n, c) { return n + c.shortcuts.length; }, 0);
    root.innerHTML =
      '<div class="ov-title"><span class="ov-avatar">' + esc(app.name[0]) + '</span>' +
      '<span class="ov-app">' + esc(app.name) + '</span>' +
      '<span class="ov-count">' + total + "</span>" +
      (opts.close === false ? "" : '<button type="button" class="ov-close" aria-label="Close overlay">&#10005;</button>') +
      '</div><div class="ov-search"><div class="ov-field">' +
      '<input type="text" placeholder="Search" autocomplete="off" spellcheck="false" aria-label="Search shortcuts">' +
      '<svg class="mag" aria-hidden="true"><use href="#i-search"/></svg></div></div>' +
      '<div class="ov-list"></div>';

    var input = $("input", root);
    var list = $(".ov-list", root);
    var sel = 0;
    var entries = [];

    function render() {
      var q = input.value.trim();
      entries = D.rankRows(app, q);
      sel = 0;
      if (!entries.length) {
        list.innerHTML = '<div class="ov-empty"><p>Nothing matches that search</p><small>Add your own in apps.json</small></div>';
        return;
      }
      var html = "";
      var lastCol = null;
      entries.forEach(function (e, i) {
        if (!q && e.collection !== lastCol) {
          html += '<div class="ov-colhead">' + esc(e.collection) + "</div>";
          lastCol = e.collection;
        }
        var alias = q && e.match.viaAlias ? '<span class="alias-tag" title="matched alias: ' + esc(e.match.alias) + '">alias</span>' : "";
        html += '<div class="ov-row' + (i === 0 ? " sel" : "") + '" role="option" data-i="' + i + '" aria-selected="' + (i === 0) + '">' +
          '<span class="ov-name">' + esc(e.row.command) + "</span>" + alias + capsHTML(e.row.keys) + "</div>";
      });
      list.innerHTML = html;
      list.scrollTop = 0;
    }

    function moveSel(d) {
      if (!entries.length) return;
      sel = Math.max(0, Math.min(entries.length - 1, sel + d));
      $$(".ov-row", list).forEach(function (r) {
        var on = Number(r.getAttribute("data-i")) === sel;
        r.classList.toggle("sel", on);
        r.setAttribute("aria-selected", String(on));
        if (on) r.scrollIntoView({ block: "nearest" });
      });
    }

    function fire(i) {
      var e = entries[i == null ? sel : i];
      if (!e) return;
      var row = $(".ov-row[data-i='" + (i == null ? sel : i) + "']", list);
      if (row) {
        row.classList.add("firing");
        setTimeout(function () { row.classList.remove("firing"); }, 240);
      }
      toast(e.row.keys, app.name);
      flashHeroEditor();
      if (opts.onFire) opts.onFire(e.row);
    }

    input.addEventListener("input", render);
    input.addEventListener("keydown", function (ev) {
      if (ev.key === "ArrowDown") { ev.preventDefault(); moveSel(1); }
      else if (ev.key === "ArrowUp") { ev.preventDefault(); moveSel(-1); }
      else if (ev.key === "Enter") { ev.preventDefault(); fire(); }
      else if (ev.key === "Escape") {
        if (input.value) { input.value = ""; render(); }
        else if (opts.onEscape) opts.onEscape();
      }
    });
    list.addEventListener("click", function (ev) {
      var row = ev.target.closest(".ov-row");
      if (row) fire(Number(row.getAttribute("data-i")));
    });
    var closeBtn = $(".ov-close", root);
    if (closeBtn) closeBtn.addEventListener("click", function () { if (opts.onEscape) opts.onEscape(); });

    render();
    return {
      root: root,
      open: function () { root.classList.add("open"); },
      close: function () { root.classList.remove("open"); input.value = ""; render(); },
      isOpen: function () { return root.classList.contains("open"); },
      focusSearch: function () { input.focus(); },
      setApp: function (a) { app = a; total = app.collections.reduce(function (n, c) { return n + c.shortcuts.length; }, 0); $(".ov-app", root).textContent = app.name; $(".ov-avatar", root).textContent = app.name[0]; $(".ov-count", root).textContent = total; render(); }
    };
  }

  /* hero editor payoff: the fired chord visibly lands */
  var heroEditor = $("#heroEditor");
  var paletteTimer = null;
  function flashHeroEditor() {
    if (!heroEditor) return;
    heroEditor.classList.add("palette-open");
    clearTimeout(paletteTimer);
    paletteTimer = setTimeout(function () { heroEditor.classList.remove("palette-open"); }, 1500);
  }

  /* ---------- shared lab settings ---------- */
  var settings = {
    trigger: "ctrl", hold_ms: DEFAULT_HOLD,
    long_press_enabled: true, instant_enabled: false,
    instant_hotkey: "Win+Alt", theme: "system", app: 0
  };
  function currentApp() { return D.APPS[settings.app]; }

  /* ---------- hero overlay + hold pill ---------- */
  var heroOverlay = buildOverlay(currentApp(), { onEscape: function () { heroOverlay.close(); } });
  $("#heroOverlayMount").appendChild(heroOverlay.root);
  var heroHold = $("#heroHold");
  bindHold(heroHold, {
    ms: function () { return DEFAULT_HOLD; },
    onStart: function () { heroHold.classList.add("holding"); },
    onDone: function () { heroOverlay.setApp(currentApp()); heroOverlay.open(); },
    onEnd: function () { heroHold.classList.remove("holding"); heroOverlay.close(); }
  });

  /* ---------- generic press-and-hold binder (pointer) ---------- */
  function bindHold(el, cfg) {
    var holding = false, start = 0, raf = null;
    function frame(now) {
      if (!holding) return;
      var p = Math.min(1, (now - start) / cfg.ms());
      if (cfg.onProgress) cfg.onProgress(p);
      if (p >= 1) { holding = false; cfg.onDone(); return; }
      raf = requestAnimationFrame(frame);
    }
    function down(ev) {
      if (ev.button != null && ev.button !== 0) return;
      ev.preventDefault();
      if (holding) return;
      // capture the pointer: the overlay (or its scrim) opens OVER this button,
      // and without capture that would fire pointerleave and dismiss the sheet
      // the instant it appeared.
      if (el.setPointerCapture && ev.pointerId != null) {
        try { el.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
      }
      holding = true; start = performance.now();
      if (cfg.onStart) cfg.onStart();
      raf = requestAnimationFrame(frame);
    }
    function up() {
      if (!holding) { if (cfg.onEnd) cfg.onEnd(); return; }
      holding = false;
      cancelAnimationFrame(raf);
      if (cfg.onProgress) cfg.onProgress(0);
      if (cfg.onEnd) cfg.onEnd();
    }
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("pointerleave", up);
    el.addEventListener("contextmenu", function (e) { e.preventDefault(); });
    return { cancel: up };
  }

  /* ---------- trigger lab ---------- */
  var mode = "hold";
  var stageOverlay = buildOverlay(currentApp(), {
    onEscape: function () { hideStageSheet(); }
  });
  $("#stageOverlayMount").appendChild(stageOverlay.root);
  var drillCaps = $("#drillCaps");
  var stageHint = $("#stageHint");
  var holdFill = $("#holdFill");
  var holdTrack = $("#holdTrack");
  var labHeld = {};       // token -> true, pointer or keyboard
  var labSummons = false;
  var labRaf = null, labStart = 0;
  var labActive = false;  // stage on screen: lab owns the keyboard, global hold pauses

  function labTokens() {
    var raw = mode === "hold" ? D.comboKeys(settings.trigger) : D.comboKeys(settings.instant_hotkey);
    return raw.map(function (t) { return t.toLowerCase(); });
  }
  function labEnabled() {
    return mode === "hold" ? settings.long_press_enabled : settings.instant_enabled;
  }
  function renderDrillCaps() {
    drillCaps.innerHTML = labTokens().map(function (t) {
      var label = D.keyLabel(t);
      return '<button type="button" class="drill-cap' + (label.length > 1 ? " word" : "") + '" data-key="' + esc(t.toLowerCase()) + '" aria-label="hold ' + esc(label) + '">' + esc(label) + "</button>";
    }).join("");
    $$(".drill-cap", drillCaps).forEach(function (cap) {
      var key = cap.getAttribute("data-key");
      cap.addEventListener("pointerdown", function (ev) {
        ev.preventDefault();
        // same reason as bindHold: the summoned sheet covers the cap, and an
        // uncaptured pointerleave would hide it on the frame it opened.
        if (cap.setPointerCapture && ev.pointerId != null) {
          try { cap.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
        }
        labPress(key, true);
      });
      ["pointerup", "pointercancel", "pointerleave"].forEach(function (evt) {
        cap.addEventListener(evt, function () { labPress(key, false); });
      });
      cap.addEventListener("contextmenu", function (e) { e.preventDefault(); });
    });
    holdTrack.style.visibility = mode === "hold" ? "visible" : "hidden";
    updateStageHint();
  }
  function updateStageHint() {
    if (!labEnabled()) {
      stageHint.textContent = mode === "hold" ? "long_press_enabled is off · flip it in the console" : "instant_enabled is off · flip it in the console";
    } else if (labSummons) {
      stageHint.textContent = mode === "hold" ? "summoned · release to hide, focus never moved" : "chord landed · Esc, click away, or press it again to dismiss";
    } else {
      stageHint.textContent = mode === "hold"
        ? "press and hold " + labTokens().map(function (t) { return D.keyLabel(t); }).join(" + ") + " for " + settings.hold_ms + " ms"
        : "press " + labTokens().map(function (t) { return D.keyLabel(t); }).join(" + ") + " together, no delay";
    }
  }
  function paintCaps() {
    $$(".drill-cap", drillCaps).forEach(function (cap) {
      var key = cap.getAttribute("data-key");
      cap.classList.toggle("held", !!labHeld[key] && !labSummons);
      cap.classList.toggle("done", labSummons);
    });
  }
  function allHeld() {
    return labTokens().every(function (t) { return labHeld[t.toLowerCase()]; });
  }
  function labPress(key, down) {
    if (!labEnabled()) return;
    key = key.toLowerCase();
    if (labTokens().indexOf(key) === -1) {
      // typing anything else disarms a hold in progress, exactly like the hook
      if (down && mode === "hold" && !labSummons) cancelLabHold();
      return;
    }
    labHeld[key] = down;
    paintCaps();
    if (down && allHeld()) {
      if (mode === "instant") { summonStageSheet(); }
      else { startLabHold(); }
    } else if (!down) {
      if (mode === "hold") { cancelLabHold(); hideStageSheet(); }
    }
    updateStageHint();
  }
  function startLabHold() {
    cancelLabHold();
    labStart = performance.now();
    function frame(now) {
      var p = Math.min(1, (now - labStart) / settings.hold_ms);
      holdFill.style.width = (p * 100).toFixed(1) + "%";
      if (p >= 1) { labRaf = null; summonStageSheet(); return; }
      labRaf = requestAnimationFrame(frame);
    }
    labRaf = requestAnimationFrame(frame);
  }
  function cancelLabHold() {
    if (labRaf) cancelAnimationFrame(labRaf);
    labRaf = null;
    holdFill.style.width = "0%";
  }
  function summonStageSheet() {
    cancelLabHold();
    holdFill.style.width = "100%";
    labSummons = true;
    stageOverlay.setApp(currentApp());
    stageOverlay.open();
    paintCaps();
    updateStageHint();
  }
  function hideStageSheet() {
    if (!labSummons) return;
    labSummons = false;
    stageOverlay.close();
    holdFill.style.width = "0%";
    paintCaps();
    updateStageHint();
  }
  $("#keyStage").addEventListener("pointerdown", function (ev) {
    // click away dismisses an instant sheet, like the real overlay
    if (mode === "instant" && labSummons && !ev.target.closest(".overlay") && !ev.target.closest(".drill-cap")) hideStageSheet();
  });

  /* lab keyboard: real keys drive the stage while it is on screen */
  var KEYMAP = { Control: "ctrl", Shift: "shift", Alt: "alt", Meta: "win", CapsLock: "caps", F13: "f13" };
  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape") {
      if (globalOpen()) { closeGlobal(); return; }
      if (labSummons && mode === "instant") { hideStageSheet(); return; }
    }
    if (!labActive || ev.repeat) return;
    var k = KEYMAP[ev.key];
    if (k) { labPress(k, true); return; }
    if (mode === "hold" && !labSummons) cancelLabHold(); // a real shortcut disarms
  });
  document.addEventListener("keyup", function (ev) {
    var k = KEYMAP[ev.key];
    if (k && labActive) labPress(k, false);
  });
  window.addEventListener("blur", function () {
    labHeld = {}; cancelLabHold(); paintCaps();
    globalCancel();
  });

  /* mode + console controls */
  var modeHold = $("#modeHold"), modeInstant = $("#modeInstant");
  function setMode(m) {
    mode = m;
    modeHold.setAttribute("aria-pressed", String(m === "hold"));
    modeInstant.setAttribute("aria-pressed", String(m === "instant"));
    if (m === "hold" && !settings.long_press_enabled) { settings.long_press_enabled = true; syncConsole(); }
    if (m === "instant" && !settings.instant_enabled) { settings.instant_enabled = true; syncConsole(); }
    labHeld = {}; cancelLabHold(); hideStageSheet();
    renderDrillCaps();
  }
  modeHold.addEventListener("click", function () { setMode("hold"); });
  modeInstant.addEventListener("click", function () { setMode("instant"); });

  var ctlTrigger = $("#ctlTrigger"), ctlHold = $("#ctlHold"), ctlChord = $("#ctlChord"), ctlApp = $("#ctlApp");
  var ctlLong = $("#ctlLong"), ctlInstant = $("#ctlInstant");
  function renderSettingsJson() {
    var j = '{\n' +
      '  <span class="k">"trigger"</span>: <span class="s">"' + esc(settings.trigger) + '"</span>,\n' +
      '  <span class="k">"hold_ms"</span>: <span class="n">' + settings.hold_ms + "</span>,\n" +
      '  <span class="k">"long_press_enabled"</span>: <span class="b">' + settings.long_press_enabled + "</span>,\n" +
      '  <span class="k">"instant_enabled"</span>: <span class="b">' + settings.instant_enabled + "</span>,\n" +
      '  <span class="k">"instant_hotkey"</span>: <span class="s">"' + esc(settings.instant_hotkey) + '"</span>,\n' +
      '  <span class="k">"theme"</span>: <span class="s">"system"</span>,\n' +
      '  <span class="k">"max_rows"</span>: <span class="n">40</span>\n}';
    $("#settingsJson").innerHTML = j;
  }
  function syncConsole() {
    ctlTrigger.value = settings.trigger;
    ctlHold.value = settings.hold_ms;
    $("#holdVal").textContent = settings.hold_ms;
    ctlChord.value = settings.instant_hotkey;
    ctlApp.value = String(settings.app);
    ctlLong.setAttribute("aria-checked", String(settings.long_press_enabled));
    ctlInstant.setAttribute("aria-checked", String(settings.instant_enabled));
    renderSettingsJson();
    updateStageHint();
  }
  ctlTrigger.addEventListener("change", function () {
    settings.trigger = ctlTrigger.value;
    labHeld = {}; cancelLabHold(); hideStageSheet(); renderDrillCaps(); renderSettingsJson();
  });
  ctlHold.addEventListener("input", function () {
    settings.hold_ms = Number(ctlHold.value);
    $("#holdVal").textContent = settings.hold_ms;
    renderSettingsJson(); updateStageHint();
  });
  ctlChord.addEventListener("change", function () {
    settings.instant_hotkey = ctlChord.value;
    labHeld = {}; hideStageSheet(); renderDrillCaps(); renderSettingsJson();
  });
  ctlApp.addEventListener("change", function () {
    settings.app = Number(ctlApp.value);
    stageOverlay.setApp(currentApp());
    heroOverlay.setApp(currentApp());
    renderSettingsJson();
    setPgApp(settings.app);
  });
  ctlLong.addEventListener("click", function () {
    settings.long_press_enabled = !settings.long_press_enabled;
    if (!settings.long_press_enabled && mode === "hold") { cancelLabHold(); hideStageSheet(); }
    syncConsole();
  });
  ctlInstant.addEventListener("click", function () {
    settings.instant_enabled = !settings.instant_enabled;
    if (!settings.instant_enabled && mode === "instant") hideStageSheet();
    syncConsole();
  });
  $("#ctlReset").addEventListener("click", function () {
    settings.trigger = "ctrl"; settings.hold_ms = DEFAULT_HOLD;
    settings.long_press_enabled = true; settings.instant_enabled = false;
    settings.instant_hotkey = "Win+Alt"; settings.app = 0;
    labHeld = {}; cancelLabHold(); hideStageSheet();
    setMode("hold"); syncConsole(); setPgApp(0);
    stageOverlay.setApp(currentApp()); heroOverlay.setApp(currentApp());
    toast("Ctrl", "defaults restored");
  });
  $("#ctlCopy").addEventListener("click", function () {
    var plain = $("#settingsJson").textContent;
    copyText(plain, $("#ctlCopy"));
  });

  /* ---------- search playground ---------- */
  var pgApp = 0, pgSel = 0, pgEntries = [];
  var pgInput = $("#pgInput"), pgList = $("#pgList");
  var pgTabs = $("#pgTabs");
  pgTabs.innerHTML = D.APPS.map(function (a, i) {
    return '<button type="button" class="app-tab" data-app="' + i + '" aria-pressed="' + (i === 0) + '"><span class="ov-avatar">' + esc(a.name[0]) + "</span>" + esc(a.name) + "</button>";
  }).join("");
  pgTabs.addEventListener("click", function (ev) {
    var b = ev.target.closest(".app-tab");
    if (b) setPgApp(Number(b.getAttribute("data-app")));
  });
  function setPgApp(i) {
    pgApp = i;
    $$(".app-tab", pgTabs).forEach(function (b) { b.setAttribute("aria-pressed", String(Number(b.getAttribute("data-app")) === i)); });
    renderPg();
  }
  function renderPg() {
    var q = pgInput.value.trim();
    var app = D.APPS[pgApp];
    pgEntries = D.rankRows(app, q);
    pgSel = 0;
    var total = app.collections.reduce(function (n, c) { return n + c.shortcuts.length; }, 0);
    $("#pgCount").textContent = q ? pgEntries.length + " of " + total + " rows · " + app.name : total + " rows · " + app.name;
    $("#pgScore").textContent = pgEntries.length && q ? "top score " + pgEntries[0].match.score : "";
    if (!pgEntries.length) {
      pgList.innerHTML = '<div class="pg-empty">Nothing matches that search<small>Add your own in apps.json</small></div>';
      return;
    }
    pgList.innerHTML = pgEntries.map(function (e, i) {
      var band = e.match.viaAlias ? "alias" : e.match.band;
      var title = e.match.viaAlias ? ' title="matched alias: ' + esc(e.match.alias) + '"' : "";
      return '<div class="pg-row' + (i === 0 ? " sel" : "") + '" role="option" data-i="' + i + '" aria-selected="' + (i === 0) + '"' + title + ">" +
        '<span class="band ' + band + '">' + band + "</span>" +
        '<span class="ov-name">' + esc(e.row.command) + "</span>" +
        '<span class="col-tag">' + esc(e.collection) + "</span>" + capsHTML(e.row.keys) + "</div>";
    }).join("");
    pgList.scrollTop = 0;
  }
  function pgMove(d) {
    if (!pgEntries.length) return;
    pgSel = Math.max(0, Math.min(pgEntries.length - 1, pgSel + d));
    $$(".pg-row", pgList).forEach(function (r) {
      var on = Number(r.getAttribute("data-i")) === pgSel;
      r.classList.toggle("sel", on);
      r.setAttribute("aria-selected", String(on));
      if (on) r.scrollIntoView({ block: "nearest" });
    });
  }
  function pgFire(i) {
    var e = pgEntries[i == null ? pgSel : i];
    if (e) { toast(e.row.keys, D.APPS[pgApp].name); flashHeroEditor(); }
  }
  pgInput.addEventListener("input", renderPg);
  pgInput.addEventListener("keydown", function (ev) {
    if (ev.key === "ArrowDown") { ev.preventDefault(); pgMove(1); }
    else if (ev.key === "ArrowUp") { ev.preventDefault(); pgMove(-1); }
    else if (ev.key === "Enter") { ev.preventDefault(); pgFire(); }
    else if (ev.key === "Escape" && pgInput.value) { pgInput.value = ""; renderPg(); }
  });
  pgList.addEventListener("click", function (ev) {
    var row = ev.target.closest(".pg-row");
    if (row) pgFire(Number(row.getAttribute("data-i")));
  });
  $("#tryChips").addEventListener("click", function (ev) {
    var c = ev.target.closest(".chip");
    if (!c) return;
    pgInput.value = c.getAttribute("data-q");
    renderPg();
    pgInput.focus();
  });
  renderPg();

  /* ---------- roster cloud ---------- */
  (function () {
    var cats = [];
    D.ROSTER.forEach(function (r) { if (cats.indexOf(r[1]) === -1) cats.push(r[1]); });
    cats.sort();
    $("#rosterRows").innerHTML = cats.map(function (cat) {
      var chips = D.ROSTER.filter(function (r) { return r[1] === cat; }).map(function (r) {
        return '<span class="app-chip"><span class="ov-avatar">' + esc(r[0][0]) + "</span>" + esc(r[0]) + "</span>";
      }).join("");
      return '<div class="cat-row"><span class="cat-name">' + esc(cat) + "</span>" + chips + "</div>";
    }).join("") + '<div class="cat-row"><span class="cat-name">+ the roster</span><span class="app-chip roster-only">64 more apps recognised by process name, waiting for rows</span></div>';
  })();

  /* ---------- focus pinned sequence ---------- */
  var focusPin = $("#focusPin");
  var caretToken = $("#caretToken");
  var laneFill = $("#laneFill");
  var fApp = $("#fApp"), fOverlay = $("#fOverlay");
  var fSteps = $$(".f-step");
  var fCalls = $$(".lane-call");
  var focusProgress = $("#focusProgress");
  var pinMetrics = { top: 0, range: 1, laneDist: 0, vertical: true };

  /* mini overlay rows inside the focus diagram */
  $("#fOvBody").innerHTML =
    '<div class="ov-field"><input type="text" placeholder="Search" tabindex="-1" aria-hidden="true"><svg class="mag" aria-hidden="true"><use href="#i-search"/></svg></div>' +
    '<div class="ov-colhead">Everyday</div>' +
    '<div class="ov-row sel"><span class="ov-name">Command palette</span>' + capsHTML("Ctrl+Shift+P") + "</div>" +
    '<div class="ov-row"><span class="ov-name">Quick open file</span>' + capsHTML("Ctrl+P") + "</div>" +
    '<div class="ov-row"><span class="ov-name">Toggle integrated terminal</span>' + capsHTML("Ctrl+Grave") + "</div>";

  function measurePin() {
    var r = focusPin.getBoundingClientRect();
    pinMetrics.top = r.top + window.scrollY;
    pinMetrics.range = Math.max(1, focusPin.offsetHeight - window.innerHeight);
    var lane = $(".f-lane");
    pinMetrics.vertical = window.innerWidth > 720 && !reduced.matches;
    pinMetrics.laneDist = pinMetrics.vertical ? lane.clientHeight * 0.84 : lane.clientWidth * 0.84;
  }
  function setFocusStep(step, p) {
    fSteps.forEach(function (s, i) { s.classList.toggle("on", i <= step); });
    fCalls.forEach(function (c, i) { c.classList.toggle("on", i === step); });
    laneFill.style.setProperty("--lane", String(p));
    focusProgress.style.setProperty("--fp", String(p));
    /* the caret token: stays home, visits the overlay on the deliberate
       Activate(), comes home BEFORE SendInput, then the app fires */
    var down = step === 1;
    caretToken.style.setProperty("--caret-y", (down ? pinMetrics.laneDist : 0) + "px");
    caretToken.classList.toggle("returned", step >= 2);
    fOverlay.classList.toggle("hot", step === 0 || step === 1);
    fApp.classList.toggle("hot", step >= 2);
    fApp.classList.toggle("fired", step >= 3);
    fOverlay.style.opacity = step >= 3 ? "0.55" : "1";
  }
  function staticFocus() {
    measurePin();
    setFocusStep(3, 1);
  }

  /* ---------- reveals + counters ---------- */
  var io = new IntersectionObserver(function (es) {
    es.forEach(function (e) {
      if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); }
    });
  }, { threshold: 0.18, rootMargin: "0px 0px -6% 0px" });
  $$(".rv").forEach(function (el) { io.observe(el); });

  var counted = new WeakSet();
  var cio = new IntersectionObserver(function (es) {
    es.forEach(function (e) {
      if (!e.isIntersecting || counted.has(e.target)) return;
      counted.add(e.target);
      var target = Number(e.target.getAttribute("data-count"));
      if (reduced.matches) { e.target.textContent = target; return; }
      var t0 = performance.now(), dur = 900;
      (function step(now) {
        var p = Math.min(1, (now - t0) / dur);
        var eased = 1 - Math.pow(1 - p, 3);
        e.target.textContent = Math.round(target * eased);
        if (p < 1) requestAnimationFrame(step);
      })(t0);
    });
  }, { threshold: 0.6 });
  $$("[data-count]").forEach(function (el) { cio.observe(el); });

  /* lab keyboard ownership while the stage is on screen */
  new IntersectionObserver(function (es) {
    es.forEach(function (e) { labActive = e.isIntersecting; if (!labActive) { labHeld = {}; cancelLabHold(); paintCaps(); } });
  }, { threshold: 0.35 }).observe($("#keyStage"));

  /* ---------- nav ---------- */
  var nav = $("#nav");
  var navLinks = $$("#navLinks a");
  var secIO = new IntersectionObserver(function (es) {
    es.forEach(function (e) {
      if (!e.isIntersecting) return;
      var id = e.target.id;
      navLinks.forEach(function (a) { a.classList.toggle("active", a.getAttribute("href") === "#" + id); });
    });
  }, { rootMargin: "-35% 0px -55% 0px" });
  ["summon", "focus", "numbers", "install"].forEach(function (id) { secIO.observe(document.getElementById(id)); });

  /* ---------- global signature: hold Ctrl anywhere ---------- */
  var globalMount = $("#globalMount");
  var holdHint = $("#holdHint");
  var hhRing = $("#hhRing");
  var RING_LEN = 69.1;
  var globalOverlay = null;
  var ctrlDown = false, otherKeys = 0, globalRaf = null, globalStart = 0, globalArmed = false;

  function globalOpen() { return globalMount.classList.contains("open"); }
  function openGlobal() {
    if (globalOpen()) return;
    if (!globalOverlay) {
      globalOverlay = buildOverlay(currentApp(), { onEscape: closeGlobal, onFire: function () { setTimeout(closeGlobal, 260); } });
      globalMount.insertBefore(globalOverlay.root, $(".ov-hint", globalMount));
    }
    globalOverlay.setApp(currentApp());
    globalOverlay.open();
    globalMount.classList.add("open");
    globalMount.setAttribute("aria-hidden", "false");
    holdHint.classList.add("hidden");
  }
  function closeGlobal() {
    if (!globalOpen()) return;
    globalOverlay.close();
    globalMount.classList.remove("open");
    globalMount.setAttribute("aria-hidden", "true");
    holdHint.classList.remove("hidden");
  }
  function globalCancel() {
    ctrlDown = false; otherKeys = 0; globalArmed = false;
    if (globalRaf) cancelAnimationFrame(globalRaf);
    globalRaf = null;
    hhRing.style.strokeDashoffset = RING_LEN;
    holdHint.classList.remove("holding");
    closeGlobal();
  }
  function globalProgress(p) {
    hhRing.style.strokeDashoffset = String(RING_LEN * (1 - p));
  }
  function startGlobalTimer(ms) {
    globalStart = performance.now();
    holdHint.classList.add("holding");
    function frame(now) {
      var p = Math.min(1, (now - globalStart) / ms);
      globalProgress(p);
      if (p >= 1) { globalRaf = null; globalArmed = false; openGlobal(); holdHint.classList.remove("holding"); return; }
      globalRaf = requestAnimationFrame(frame);
    }
    globalRaf = requestAnimationFrame(frame);
  }
  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Control") {
      if (ev.repeat || labActive || globalOpen()) return;
      if (otherKeys > 0) return;
      ctrlDown = true;
      startGlobalTimer(DEFAULT_HOLD);
    } else if (ctrlDown && !globalOpen()) {
      otherKeys++;
      // typing a real shortcut disarms the hold, keys are never swallowed
      if (globalRaf) { cancelAnimationFrame(globalRaf); globalRaf = null; globalProgress(0); holdHint.classList.remove("holding"); }
    }
    if (globalOpen() && globalOverlay) {
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        ev.preventDefault();
        var inp = $("input", globalOverlay.root);
        if (document.activeElement !== inp) inp.focus();
        inp.dispatchEvent(new KeyboardEvent("keydown", { key: ev.key, bubbles: true, cancelable: true }));
      } else if (ev.key === "Enter" && document.activeElement !== $("input", globalOverlay.root)) {
        ev.preventDefault();
        $(".ov-row.sel", globalOverlay.root) && $(".ov-row.sel", globalOverlay.root).click();
      }
    }
  });
  document.addEventListener("keyup", function (ev) {
    if (ev.key === "Control") {
      ctrlDown = false;
      if (globalRaf) { cancelAnimationFrame(globalRaf); globalRaf = null; }
      globalProgress(0);
      holdHint.classList.remove("holding");
      closeGlobal();
    } else if (otherKeys > 0) {
      otherKeys--;
    }
  });
  $("#globalScrim").addEventListener("pointerdown", function () { closeGlobal(); });
  bindHold(holdHint, {
    ms: function () { return DEFAULT_HOLD; },
    onStart: function () { holdHint.classList.add("holding"); },
    onProgress: globalProgress,
    onDone: openGlobal,
    onEnd: function () { holdHint.classList.remove("holding"); globalProgress(0); closeGlobal(); }
  });

  /* ---------- copy buttons ---------- */
  function copyText(text, btn) {
    function done() {
      var old = btn.textContent;
      btn.textContent = "copied ✓";
      setTimeout(function () { btn.textContent = old; }, 1400);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done, function () { fallback(); });
    } else fallback();
    function fallback() {
      var ta = document.createElement("textarea");
      ta.value = text; ta.style.position = "fixed"; ta.style.opacity = "0";
      document.body.appendChild(ta); ta.select();
      try { document.execCommand("copy"); done(); } catch (e) { /* ignore */ }
      document.body.removeChild(ta);
    }
  }
  $$(".copy-btn").forEach(function (b) {
    b.addEventListener("click", function () { copyText(b.getAttribute("data-copy"), b); });
  });

  /* ---------- event-driven scroll engine ---------- */
  var scrollDirty = true, running = false;
  var heroPlanes = $$("[data-plane]");
  var heroEl = $("#hero");
  function tick() {
    running = false;
    if (scrollDirty) {
      scrollDirty = false;
      var y = window.scrollY;
      nav.classList.toggle("scrolled", y > 8);
      if (!reduced.matches) {
        /* hero parallax: three independent depth planes */
        var hr = heroEl.getBoundingClientRect();
        if (hr.bottom > 0 && hr.top < window.innerHeight) {
          var p = Math.max(0, Math.min(1, -hr.top / Math.max(1, hr.height)));
          heroPlanes.forEach(function (el) {
            var depth = Number(el.getAttribute("data-plane"));
            var dy = (p * depth * -220).toFixed(1);
            var base = el.id === "heroOverlayMount" ? "translate(-50%, -50%) " : "";
            el.style.transform = base + "translate3d(0," + dy + "px,0)";
          });
        }
        /* pinned focus sequence */
        if (window.innerWidth > 720) {
          var fr = focusPin.getBoundingClientRect();
          if (fr.top < window.innerHeight && fr.bottom > 0) {
            var fp = Math.max(0, Math.min(1, (y - pinMetrics.top) / pinMetrics.range));
            setFocusStep(Math.min(3, Math.floor(fp * 4)), fp);
          }
        }
      }
    }
  }
  function requestTick() {
    scrollDirty = true;
    if (!running) { running = true; requestAnimationFrame(tick); }
  }
  window.addEventListener("scroll", requestTick, { passive: true });
  window.addEventListener("resize", function () { measurePin(); requestTick(); }, { passive: true });

  /* ---------- boot ---------- */
  function boot() {
    measurePin();
    syncConsole();
    renderDrillCaps();
    if (reduced.matches || window.innerWidth <= 720) staticFocus();
    requestTick();
    requestAnimationFrame(function () { heroEl.classList.add("in"); });
    var clock = $("#tbClock");
    function tellTime() {
      var d = new Date();
      clock.textContent = String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
    }
    tellTime();
    setInterval(tellTime, 30000);
  }
  reduced.addEventListener("change", function () {
    if (reduced.matches || window.innerWidth <= 720) staticFocus();
    requestTick();
  });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})();