// O que dá para fazer em um app que não está na frente. atras PID APELIDO REGISTRO
import AppKit
import ApplicationServices
let pid = pid_t(CommandLine.arguments[1])!, tag = CommandLine.arguments[2], logFile = CommandLine.arguments[3]
if CommandLine.arguments[1] == "capa" {
  let a = AXUIElementCreateApplication(NSWorkspace.shared.runningApplications.first { $0.localizedName == "TextEdit" }!.processIdentifier); var v: CFTypeRef?
  AXUIElementCopyAttributeValue(a, "AXWindows" as CFString, &v)
  for w in v as? [AXUIElement] ?? [] { var p = CGPoint(x: 0, y: 30), z = CGSize(width: 1900, height: 1000)
    AXUIElementSetAttributeValue(w, "AXPosition" as CFString, AXValueCreate(.cgPoint, &p)!); AXUIElementSetAttributeValue(w, "AXSize" as CFString, AXValueCreate(.cgSize, &z)!) }
  exit(0) }
func nap(_ s: Double) { RunLoop.current.run(until: Date(timeIntervalSinceNow: s)) }
func get(_ e: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, n as CFString, &v) == .success ? v : nil }
func str(_ e: AXUIElement, _ n: String) -> String { get(e, n) as? String ?? "" }
func kids(_ e: AXUIElement) -> [AXUIElement] { get(e, "AXChildren") as? [AXUIElement] ?? [] }
func rect(_ e: AXUIElement) -> CGRect { var p = CGPoint.zero, s = CGSize.zero
  if let v = get(e, "AXPosition") { AXValueGetValue(v as! AXValue, .cgPoint, &p) }; if let v = get(e, "AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }; return CGRect(origin: p, size: s) }
func find(_ e: AXUIElement, _ ok: (AXUIElement) -> Bool, _ depth: Int = 0) -> AXUIElement? { if ok(e) { return e }; if depth > 45 { return nil }
  for k in kids(e) { if let f = find(k, ok, depth + 1) { return f } }; return nil }
func name(_ e: AXUIElement) -> String { [str(e, "AXTitle"), str(e, "AXDescription"), str(e, "AXValue")].first { !$0.isEmpty } ?? "" }
func front() -> String { NSWorkspace.shared.frontmostApplication?.localizedName ?? "?" }
func mouse() -> CGPoint { CGEvent(source: nil)!.location }
var seen = 0
func news() -> String { let all = ((try? String(contentsOfFile: logFile, encoding: .utf8)) ?? "").split(separator: "\n").filter { $0.hasPrefix(tag + " ") }; let n = all.dropFirst(seen).map { $0.dropFirst(tag.count + 1) }; seen = all.count; return n.joined(separator: " | ") }
let app = AXUIElementCreateApplication(pid); AXUIElementSetMessagingTimeout(app, 3)
let board = NSPasteboard.general
func t(_ what: String, _ act: () -> String) { let f = front(), m = mouse(), c = board.changeCount; _ = news(); let r = act(); nap(0.9)
  var bad = ""; if front() != f { bad += " FRENTE:\(f)->\(front())" }; if mouse() != m { bad += " MOUSE" }; if board.changeCount != c { bad += " COPIA" }
  print("  [\(what)] \(r) => \(news())\(bad.isEmpty ? "" : "   !!!" + bad)") }
func act(_ e: AXUIElement?, _ a: String) -> String { guard let e else { return "não achei" }; return "\(a)=\(AXUIElementPerformAction(e, a as CFString).rawValue)" }
func set(_ e: AXUIElement?, _ a: String, _ v: CFTypeRef) -> String { guard let e else { return "não achei" }; var ok: DarwinBoolean = false; AXUIElementIsAttributeSettable(e, a as CFString, &ok); return "\(a) pode=\(ok) r=\(AXUIElementSetAttributeValue(e, a as CFString, v).rawValue)" }
func windowID() -> (Int, CGRect) { for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? [] where (w["kCGWindowOwnerPID"] as? Int32) == pid && (w["kCGWindowLayer"] as? Int) == 0 {
  let r = CGRect(dictionaryRepresentation: w["kCGWindowBounds"] as! NSDictionary)!; if r.width > 100 { return (w["kCGWindowNumber"] as! Int, r) } }; return (0, .zero) }
func click(_ e: AXUIElement?, fields: Bool) -> String { guard let e else { return "não achei" }; let r = rect(e), p = CGPoint(x: r.midX, y: r.midY), w = windowID().0
  for k in [CGEventType.leftMouseDown, .leftMouseUp] { let ev = CGEvent(mouseEventSource: nil, mouseType: k, mouseCursorPosition: p, mouseButton: .left)!; ev.setIntegerValueField(.mouseEventClickState, value: 1)
    if fields { for f in [91, 92, 51] { ev.setIntegerValueField(CGEventField(rawValue: UInt32(f))!, value: Int64(w)) } }
    ev.postToPid(pid); nap(0.05) }; return "em \(Int(p.x)),\(Int(p.y)) janela \(w)" }
func key(_ c: CGKeyCode, _ s: String? = nil, _ f: CGEventFlags = []) { for d in [true, false] { let ev = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: d)!; ev.flags = f
  if let s { let u = Array(s.utf16); ev.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u) }; ev.postToPid(pid); nap(0.02) } }
func write(_ s: String) -> String { for c in s { key(0, String(c)) }; return "teclas" }
func menu(_ ch: String, _ mods: Int) -> AXUIElement? { guard let b = get(app, "AXMenuBar") else { return nil }; return find(b as! AXUIElement, { str($0, "AXMenuItemCmdChar") == ch && (get($0, "AXMenuItemCmdModifiers") as? Int) == mods }) }
AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue); AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue); nap(3.5)
print("== \(tag) pid \(pid), na frente: \(front()), janela \(windowID())")
let shot = "/tmp/janela-\(tag).png"; let p = Process(); p.launchPath = "/usr/sbin/screencapture"; p.arguments = ["-x", "-o", "-l\(windowID().0)", shot]; p.launch(); p.waitUntilExit()
if let b = NSBitmapImageRep(data: (try? Data(contentsOf: URL(fileURLWithPath: shot))) ?? Data()) { print("  foto da janela coberta: \(b.pixelsWide)x\(b.pixelsHigh) cor \(b.colorAt(x: b.pixelsWide - 60, y: b.pixelsHigh / 2)?.description ?? "?")") } else { print("  sem foto da janela") }
let wins = get(app, "AXWindows") as? [AXUIElement] ?? []
print("  AXWindows \(wins.count), focada \(get(app, "AXFocusedWindow") != nil), principal \(get(app, "AXMainWindow") != nil), elemento focado: \(get(app, "AXFocusedUIElement").map { str($0 as! AXUIElement, "AXRole") } ?? "nenhum")")
func el(_ n: String, _ roles: [String] = []) -> AXUIElement? { for w in wins { if let f = find(w, { name($0).hasPrefix(n) && (roles.isEmpty || roles.contains(str($0, "AXRole"))) }) { return f } }; return nil }
if CommandLine.arguments.count > 4 { // app nativo
  for cmd in CommandLine.arguments.dropFirst(4) { let parts = cmd.components(separatedBy: "=")
    switch parts[0] {
    case "menu": t("menu cmd+\(parts[1])") { let m = menu(parts[1], 0); return act(m, "AXPress") + " " + (m.map(name) ?? "") + " janelas: \((get(app, "AXWindows") as? [AXUIElement])?.count ?? 0)" }; print("     janelas agora: \((get(app, "AXWindows") as? [AXUIElement] ?? []).map { str($0, "AXTitle") })")
    case "press": t("press \(parts[1])") { act(el(parts[1]), "AXPress") }
    case "click": t("clique \(parts[1])") { click(el(parts[1]), fields: true) }
    case "row": t("linha \(parts[1])") { guard let e = el(parts[1]) else { return "não achei" }; var x = e; for _ in 0..<5 { if str(x, "AXRole") == "AXRow" { break }; guard let q = get(x, "AXParent") else { break }; x = q as! AXUIElement }; return str(x, "AXRole") + " " + set(x, "AXSelected", kCFBooleanTrue) }
    case "keys": t("teclas \(parts[1])") { write(parts[1]) }
    case "text": t("AXSelectedText") { let f = get(app, "AXFocusedUIElement").map { $0 as! AXUIElement } ?? (get(app, "AXWindows") as? [AXUIElement])?.first.flatMap { find($0, { str($0, "AXRole") == "AXTextArea" }) }; return set(f, "AXSelectedText", parts[1] as CFString) + " papel \(f.map { str($0, "AXRole") } ?? "-")" }
    case "enter": t("enter") { key(36); return "tecla" }
    case "close": t("fechar janela") { guard let w = (get(app, "AXWindows") as? [AXUIElement])?.first, let b = get(w, "AXCloseButton") else { return "sem botão" }; return act((b as! AXUIElement), "AXPress") }
    default: break }
    let ws = get(app, "AXWindows") as? [AXUIElement] ?? []
    print("     título: \(ws.first.map { str($0, "AXTitle") } ?? "-"); texto: \(ws.first.flatMap { find($0, { ["AXTextArea"].contains(str($0, "AXRole")) }) }.map { String(str($0, "AXValue").prefix(60)) } ?? "-"); mostrador: \(ws.first.flatMap { find($0, { str($0, "AXRole") == "AXStaticText" }) }.map { str($0, "AXValue") } ?? "-"); folha: \(ws.first.flatMap { find($0, { str($0, "AXRole") == "AXSheet" }) } != nil)") }
  exit(0) }
print("  achou: botão \(el("Botao") != nil) elo \(el("Elo") != nil) solto \(el("Solto") != nil) campo \(el("Campo") != nil) área \(el("Area") != nil) rico \(el("Rico") != nil)")
for n in ["Botao", "Solto", "Baixo", "Elo", "Campo"] { if let e = el(n) { var a: CFArray?; AXUIElementCopyActionNames(e, &a); print("    \(n): \(str(e, "AXRole")) \(a as? [String] ?? []) \(rect(e))") } }
t("press botão") { act(el("Botao"), "AXPress") }
t("press solto") { act(el("Solto"), "AXPress") }
t("press baixo") { act(el("Baixo"), "AXPress") }
t("press elo") { act(el("Elo"), "AXPress") }
t("press caixa") { act(el("Caixa"), "AXPress") }
t("press longe") { act(el("Longe"), "AXPress") }
t("valor no campo") { set(el("Campo"), "AXValue", "Olá, ação" as CFString) }
t("foco no campo") { set(el("Campo"), "AXFocused", kCFBooleanTrue) }
t("selectedText no campo") { set(el("Campo"), "AXSelectedText", " mais" as CFString) }
t("teclas no campo") { write("tecê") }
t("enter tecla") { key(36); return "" }
t("enter AXConfirm") { act(el("Campo"), "AXConfirm") }
t("cmd+a tecla") { key(0, nil, .maskCommand); key(51); return "" }
t("foco na área") { set(el("Area"), "AXFocused", kCFBooleanTrue) }
t("selectedText na área") { set(el("Area"), "AXSelectedText", "XY" as CFString) }
t("teclas na área") { write("zé") }
t("valor no rico") { set(el("Rico"), "AXValue", "novo rico" as CFString) }
t("foco no rico") { set(el("Rico"), "AXFocused", kCFBooleanTrue) }
t("teclas no rico") { write("wé") }
t("clique botão") { click(el("Botao"), fields: false) }
t("clique botão com janela") { click(el("Botao"), fields: true) }
t("clique solto com janela") { click(el("Solto"), fields: true) }
t("rolar até longe") { act(el("Longe"), "AXScrollToVisible") }
t("roda") { let (w, r) = windowID(); let ev = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -300, wheel2: 0, wheel3: 0)!; ev.location = CGPoint(x: r.midX, y: r.midY + 100); for f in [91, 92, 51] { ev.setIntegerValueField(CGEventField(rawValue: UInt32(f))!, value: Int64(w)) }; ev.postToPid(pid); return "" }
t("page down tecla") { key(121); return "" }
