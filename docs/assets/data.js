/* shortcut-sheet landing: data grounded in src/data/apps.json (v0.4.0).
   Rows below are verbatim from the compiled-in catalog. Key labels mirror
   src/data/key.rs Key::label(). searchScore is a faithful port of
   src/ui.rs search_score / best_score, bands and alias decay included. */
(function () {
  "use strict";

  var APPS = [
    {
      name: "Visual Studio Code",
      category: "Development & Coding",
      exe: ["code.exe", "code-insiders.exe"],
      collections: [
        {
          name: "Everyday",
          shortcuts: [
            { command: "New file", keys: "Ctrl+N" },
            { command: "Open file", keys: "Ctrl+O" },
            { command: "Save", keys: "Ctrl+S" },
            { command: "Find", keys: "Ctrl+F" },
            { command: "Replace", keys: "Ctrl+H" },
            { command: "Command palette", keys: "Ctrl+Shift+P", aliases: ["show commands"] },
            { command: "Quick open file", keys: "Ctrl+P" },
            { command: "Toggle integrated terminal", keys: "Ctrl+Grave" },
            { command: "Toggle sidebar", keys: "Ctrl+B" }
          ]
        },
        {
          name: "Editing",
          shortcuts: [
            { command: "Copy line up", keys: "Shift+Alt+Up" },
            { command: "Copy line down", keys: "Shift+Alt+Down" },
            { command: "Move line up", keys: "Alt+Up" },
            { command: "Move line down", keys: "Alt+Down" },
            { command: "Delete line", keys: "Ctrl+Shift+K" },
            { command: "Toggle line comment", keys: "Ctrl+Slash" },
            { command: "Toggle block comment", keys: "Shift+Alt+A" },
            { command: "Format document", keys: "Shift+Alt+F" },
            { command: "Add next occurrence to selection", keys: "Ctrl+D" },
            { command: "Select all occurrences", keys: "Ctrl+Shift+L" },
            { command: "Select line", keys: "Ctrl+L" },
            { command: "Expand selection", keys: "Ctrl+Shift+BracketClose" },
            { command: "Shrink selection", keys: "Ctrl+Shift+BracketOpen" },
            { command: "Indent", keys: "Tab" },
            { command: "Outdent", keys: "Shift+Tab" }
          ]
        },
        {
          name: "Going places",
          shortcuts: [
            { command: "Go to line", keys: "Ctrl+G" },
            { command: "Go to definition", keys: "F12" },
            { command: "Peek definition", keys: "Alt+F12" },
            { command: "Go to symbol", keys: "Ctrl+Shift+O" },
            { command: "Go back", keys: "Alt+Left" },
            { command: "Go forward", keys: "Alt+Right" },
            { command: "Scroll line up", keys: "Ctrl+Up" },
            { command: "Scroll line down", keys: "Ctrl+Down" },
            { command: "Go to beginning of file", keys: "Ctrl+Home" },
            { command: "Go to end of file", keys: "Ctrl+End" },
            { command: "Next problem", keys: "F8" },
            { command: "Rename symbol", keys: "F2" }
          ]
        }
      ]
    },
    {
      name: "Google Chrome",
      category: "Browsers & Internet",
      exe: ["chrome.exe", "chrome_beta.exe", "chrome_dev.exe"],
      collections: [
        {
          name: "Tabs and windows",
          shortcuts: [
            { command: "New tab", keys: "Ctrl+T" },
            { command: "New window", keys: "Ctrl+N" },
            { command: "New incognito window", keys: "Ctrl+Shift+N" },
            { command: "Close tab", keys: "Ctrl+W" },
            { command: "Reopen closed tab", keys: "Ctrl+Shift+T" },
            { command: "Next tab", keys: "Ctrl+Tab" },
            { command: "Previous tab", keys: "Ctrl+Shift+Tab" },
            { command: "Switch to tab 1", keys: "Ctrl+1" },
            { command: "Switch to tab 2", keys: "Ctrl+2" },
            { command: "Switch to tab 3", keys: "Ctrl+3" },
            { command: "Switch to last tab", keys: "Ctrl+9" }
          ]
        },
        {
          name: "Page and address",
          shortcuts: [
            { command: "Focus address bar", keys: "Ctrl+L", aliases: ["omnibox", "type a url"] },
            { command: "Find in page", keys: "Ctrl+F" },
            { command: "Reload", keys: "Ctrl+R" },
            { command: "Hard reload", keys: "Ctrl+Shift+R" },
            { command: "Go home", keys: "Alt+Home" },
            { command: "Back", keys: "Alt+Left" },
            { command: "Forward", keys: "Alt+Right" },
            { command: "View source", keys: "Ctrl+U" },
            { command: "Developer tools", keys: "Ctrl+Shift+I", aliases: ["inspect element"] },
            { command: "Print", keys: "Ctrl+P" },
            { command: "Save page", keys: "Ctrl+S" },
            { command: "Downloads", keys: "Ctrl+J" },
            { command: "History", keys: "Ctrl+H" },
            { command: "Clear browsing data", keys: "Ctrl+Shift+Delete" },
            { command: "Bookmarks bar", keys: "Ctrl+Shift+B" },
            { command: "Full screen", keys: "F11" },
            { command: "Zoom in", keys: "Ctrl+Equals" },
            { command: "Zoom out", keys: "Ctrl+Minus" },
            { command: "Reset zoom", keys: "Ctrl+0" }
          ]
        }
      ]
    },
    {
      name: "Microsoft Excel",
      category: "Productivity & Office",
      exe: ["excel.exe"],
      collections: [
        {
          name: "Formatting Cells",
          shortcuts: [
            { command: "Apply General format", keys: "Ctrl+Shift+Grave" },
            { command: "Apply Number format", keys: "Ctrl+Shift+1" },
            { command: "Apply Currency format", keys: "Ctrl+Shift+4" },
            { command: "Apply Date format", keys: "Ctrl+Shift+3" },
            { command: "Apply or remove bold formatting", keys: "Ctrl+B" },
            { command: "Apply or remove italic formatting", keys: "Ctrl+I" },
            { command: "Apply or remove strikethrough formatting", keys: "Ctrl+5" },
            { command: "Apply or remove underline", keys: "Ctrl+U" },
            { command: "Format Cells dialog", keys: "Ctrl+1" }
          ]
        },
        {
          name: "Inside the Ribbon",
          shortcuts: [
            { command: "Open the File menu", keys: "Alt+F" },
            { command: "Show the Home tab", keys: "Alt+H" },
            { command: "Show the Insert tab", keys: "Alt+N" },
            { command: "Show the Layout tab", keys: "Alt+P" },
            { command: "Show the Formulas tab", keys: "Alt+U" },
            { command: "Show the Data tab", keys: "Alt+A" },
            { command: "Show the Review tab", keys: "Alt+R" },
            { command: "Show the View tab", keys: "Alt+W" }
          ]
        },
        {
          name: "Cell navigation",
          shortcuts: [
            { command: "Edit the active cell", keys: "F2" },
            { command: "Move one cell down", keys: "Down" },
            { command: "Move to the edge of the data region", keys: "Ctrl+Right" },
            { command: "Select the whole column", keys: "Ctrl+Space" },
            { command: "Select the whole row", keys: "Shift+Space" },
            { command: "Insert the current date", keys: "Ctrl+Semicolon" },
            { command: "Insert the current time", keys: "Ctrl+Shift+Semicolon" },
            { command: "AutoSum", keys: "Alt+Equals" },
            { command: "Create a filter", keys: "Ctrl+Shift+L" },
            { command: "Go to beginning of sheet", keys: "Ctrl+Home" }
          ]
        }
      ]
    }
  ];

  /* The 26 filled profiles, verbatim names and categories from apps.json. */
  var ROSTER = [
    ["Visual Studio Code", "Development & Coding"],
    ["Google Chrome", "Browsers & Internet"],
    ["Microsoft Edge", "Browsers & Internet"],
    ["Brave", "Browsers & Internet"],
    ["Mozilla Firefox", "Browsers & Internet"],
    ["Discord", "Communication"],
    ["Sublime Text", "Development & Coding"],
    ["Notepad++", "Development & Coding"],
    ["JetBrains IntelliJ IDEA", "Development & Coding"],
    ["Android Studio", "Development & Coding"],
    ["Microsoft Visual Studio", "Development & Coding"],
    ["Adobe Photoshop", "Graphics & Design"],
    ["Adobe Illustrator", "Graphics & Design"],
    ["GIMP", "Graphics & Design"],
    ["Inkscape", "Graphics & Design"],
    ["Figma", "Graphics & Design"],
    ["Microsoft Word", "Productivity & Office"],
    ["Microsoft Excel", "Productivity & Office"],
    ["Microsoft PowerPoint", "Productivity & Office"],
    ["Microsoft Outlook", "Productivity & Office"],
    ["Microsoft Windows Terminal", "Miscellaneous"],
    ["File Explorer", "Miscellaneous"],
    ["Microsoft Calculator", "Utilities & Tools"],
    ["Spotify", "Media Players"],
    ["VLC media player", "Media Players"],
    ["OBS Studio", "Utilities & Tools"]
  ];

  /* src/data/key.rs Key::label(), word-for-word. */
  var LABELS = {
    ctrl: "Ctrl", shift: "Shift", alt: "Alt", win: "Win",
    caps: "Caps", capslock: "Caps", numlock: "Num", scrolllock: "Scroll",
    prtsc: "PrtSc", printscreen: "PrtSc", pause: "Pause", menu: "Menu", apps: "Menu",
    enter: "Enter", esc: "Esc", escape: "Esc", tab: "Tab", space: "Space",
    backspace: "Bksp", delete: "Del", insert: "Ins", home: "Home", end: "End",
    pageup: "PgUp", pagedown: "PgDn",
    up: "\u2191", down: "\u2193", left: "\u2190", right: "\u2192",
    minus: "-", equals: "=", comma: ",", period: ".", semicolon: ";",
    quote: "'", slash: "/", backslash: "\\",
    bracketopen: "[", bracketclose: "]", grave: "`"
  };

  function keyLabel(token) {
    var t = String(token).toLowerCase();
    if (LABELS[t]) return LABELS[t];
    if (/^f\d{1,2}$/.test(t)) return t.toUpperCase();
    if (t.length === 1) return t.toUpperCase();
    return token;
  }

  function comboKeys(combo) {
    return String(combo).split("+").map(function (t) { return t.trim(); }).filter(Boolean);
  }

  /* Port of src/ui.rs search_score. Bands: prefix 1e6, initials 9e5,
     substring 5e5, subsequence 1e5. Returns null for no match. */
  function searchScore(haystack, needle) {
    if (!needle) return 0;
    var h = haystack.toLowerCase();
    var n = needle.toLowerCase().split(" ").join("");
    if (!n) return 0;
    var compact = h.replace(/\s+/g, "");
    if (compact.indexOf(n) === 0) return 1000000 - compact.length;
    var initials = h.split(/\s+/).filter(Boolean).map(function (w) { return w[0]; }).join("").toLowerCase();
    if (initials.indexOf(n) === 0) return 900000 - initials.length;
    var pos = compact.indexOf(n);
    if (pos !== -1) return 500000 - pos - compact.length;
    var ci = 0, hits = 0, gaps = 0, sinceLast = 0;
    for (var k = 0; k < n.length; k++) {
      var found = false;
      while (ci < compact.length) {
        var tried = compact[ci++];
        sinceLast++;
        if (tried === n[k]) { found = true; hits++; gaps += sinceLast - 1; sinceLast = 0; break; }
      }
      if (!found) return null;
    }
    return hits === n.length ? 100000 - gaps - compact.length : null;
  }

  var ALIAS_DECAY = 50000;

  /* Best score across the label and every alias; returns {score, band, viaAlias}. */
  function bestScore(row, needle) {
    if (!needle) return { score: 0, band: "all", viaAlias: false };
    var names = [row.command].concat(row.aliases || []);
    var best = null;
    for (var i = 0; i < names.length; i++) {
      var s = searchScore(names[i], needle);
      if (s === null) continue;
      var adj = i === 0 ? s : s - ALIAS_DECAY;
      if (!best || adj > best.score) {
        best = { score: adj, band: bandOf(s), viaAlias: i > 0, alias: i > 0 ? names[i] : null };
      }
    }
    return best;
  }

  function bandOf(raw) {
    if (raw >= 900000) return "prefix";
    if (raw >= 800000) return "initials";
    if (raw >= 400000) return "substring";
    return "subsequence";
  }

  /* Stable rank, dataset order preserved for equal scores (rank_preserves_order_for_equal_scores). */
  function rankRows(app, needle) {
    var out = [];
    app.collections.forEach(function (col) {
      col.shortcuts.forEach(function (row) {
        var m = bestScore(row, needle);
        if (m) out.push({ row: row, collection: col.name, match: m });
      });
    });
    if (!needle) return out;
    return out
      .map(function (e, i) { return { e: e, i: i }; })
      .sort(function (a, b) { return b.e.match.score - a.e.match.score || a.i - b.i; })
      .map(function (x) { return x.e; });
  }

  window.SS_DATA = {
    APPS: APPS,
    ROSTER: ROSTER,
    keyLabel: keyLabel,
    comboKeys: comboKeys,
    searchScore: searchScore,
    bestScore: bestScore,
    rankRows: rankRows
  };
})();