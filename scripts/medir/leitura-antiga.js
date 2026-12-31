
ObjC.import("CoreGraphics");
ObjC.import("Foundation");

function listWindows() {
  const out = [];
  try {
    const opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
    const list = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(opts, 0))) || [];
    for (let i = 0; i < list.length; i++) {
      const w = list[i];
      const app = String((w && w.kCGWindowOwnerName) || "");
      if (!app || Number(w.kCGWindowLayer) !== 0 || app.toLowerCase() === "opendive") continue;
      out.push({ app: app, title: String(w.kCGWindowName || "") });
    }
  } catch (e) {}
  return out;
}

function resolveTopTargetProcess(se) {
  let front = null;
  try { front = se.applicationProcesses.whose({ frontmost: true })[0]; } catch (e) {}
  if (front) {
    let fname = "";
    let fbundle = "";
    try { fname = String(front.name() || ""); } catch (e) {}
    try { fbundle = String(front.bundleIdentifier() || ""); } catch (e) {}
    const isSelf = fname.toLowerCase() === "opendive" || fbundle === "dev.opendive.desktop";
    if (!isSelf) {
      return front;
    }
  }

  // When OpenDive itself is frontmost (user clicked Executar inside OpenDive),
  // inspect WindowServer z-order (layer 0) to target the window immediately behind OpenDive.
  try {
    const opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
    const rawList = $.CGWindowListCopyWindowInfo(opts, 0);
    const list = ObjC.deepUnwrap(ObjC.castRefToObject(rawList)) || [];
    for (let i = 0; i < list.length; i++) {
      const w = list[i];
      if (!w || Number(w.kCGWindowLayer) !== 0) continue;
      const owner = String(w.kCGWindowOwnerName || "");
      const pid = Number(w.kCGWindowOwnerPID || 0);
      if (!owner || owner.toLowerCase() === "opendive" || owner === "Window Server") continue;
      if (pid > 0) {
        const matches = se.applicationProcesses.whose({ unixId: pid });
        if (matches && matches.length > 0) {
          return matches[0];
        }
      }
      const byName = se.applicationProcesses.whose({ name: owner });
      if (byName && byName.length > 0) {
        return byName[0];
      }
    }
  } catch (e) {}

  return front;
}

function run(argv) {
  const maxElements = argv.length > 0 ? parseInt(argv[0], 10) : 60;
  const se = Application("System Events");
  // Left empty on purpose: when the front app cannot be read, the capture must fail
  // instead of passing the privacy check as if it were the desktop.
  let activeApp = "";
  let bundleId = "";
  let windowTitle = "";
  const elements = [];

  try {
    const target = resolveTopTargetProcess(se);
    if (target) {
      activeApp = target.name() || "";
      try { bundleId = target.bundleIdentifier() || ""; } catch (e) {}
      const wins = target.windows();
      if (wins && wins.length > 0) {
        const win = wins[0];
        try { windowTitle = win.name() || ""; } catch (e) {}

        const interestingRoles = new Set([
          "AXButton", "AXTextField", "AXTextArea", "AXLink",
          "AXMenuItem", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
          "AXTabButton", "AXComboBox", "AXStaticText", "AXSearchField"
        ]);

        const queue = [win];
        let visited = 0;
        while (queue.length > 0 && elements.length < maxElements && visited < 350) {
          const node = queue.shift();
          visited++;
          try {
            const role = node.role();
            if (interestingRoles.has(role)) {
              let title = "";
              let value = null;
              try { title = node.title() || node.description() || node.name() || ""; } catch (e) {}
              try {
                const rawVal = node.value();
                if (typeof rawVal === "string" && rawVal.length > 0 && rawVal.length <= 160) {
                  value = rawVal;
                }
              } catch (e) {}
              if (title || value) {
                const pos = node.position();
                const sz = node.size();
                if (pos && sz && sz[0] > 4 && sz[1] > 4) {
                  elements.push({
                    role: String(role),
                    title: String(title || value || "").slice(0, 120),
                    value: value ? String(value).slice(0, 120) : null,
                    x: Number(pos[0]),
                    y: Number(pos[1]),
                    width: Number(sz[0]),
                    height: Number(sz[1])
                  });
                }
              }
            }
            const children = node.uiElements();
            if (children && children.length > 0) {
              for (let i = 0; i < Math.min(children.length, 40); i++) {
                queue.push(children[i]);
              }
            }
          } catch (e) {}
        }
      }
    }
  } catch (e) {}

  return JSON.stringify({
    active_app: activeApp,
    bundle_id: bundleId,
    window_title: windowTitle,
    elements: elements,
    windows: listWindows()
  });
}
