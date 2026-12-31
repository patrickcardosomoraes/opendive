import AppKit
import ApplicationServices
var allowKey = true
class Bar: NSPanel {
  override var canBecomeKey: Bool { allowKey }
  override var canBecomeMain: Bool { false }
}
class Helper: NSPanel { override var canBecomeKey: Bool { true } }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
func spin(_ s: Double) { RunLoop.main.run(until: Date().addingTimeInterval(s)) }
func pump(_ s: Double) {
  let end = Date().addingTimeInterval(s)
  while Date() < end { if let e = app.nextEvent(matching: .any, until: Date().addingTimeInterval(0.005), inMode: .default, dequeue: true) { app.sendEvent(e) } }
}
func attr(_ e: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, n as CFString, &v) == .success ? v : nil }
func editor() -> pid_t { NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit").first?.processIdentifier ?? 0 }
func text() -> String {
  let a = AXUIElementCreateApplication(editor())
  guard let w = (attr(a, "AXWindows") as? [AXUIElement])?.first else { return "sem janela" }
  func find(_ e: AXUIElement) -> String? {
    if attr(e, "AXRole") as? String == "AXTextArea" { return attr(e, "AXValue") as? String }
    for c in attr(e, "AXChildren") as? [AXUIElement] ?? [] { if let t = find(c) { return t } }
    return nil
  }
  return find(w) ?? "sem texto"
}
func focused() -> String {
  guard let f = attr(AXUIElementCreateSystemWide(), "AXFocusedApplication") else { return "ninguém" }
  var p: pid_t = 0; AXUIElementGetPid(f as! AXUIElement, &p)
  return p == editor() ? "TextEdit" : p == getpid() ? "barra" : "pid \(p)"
}
func key(_ s: String) { let u = Array(s.utf16); for d in [true, false] { let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: d)!; e.keyboardSetUnicodeString(stringLength: 1, unicodeString: u); e.post(tap: .cghidEventTap) } }
let win = NSWindow(contentRect: NSRect(x: 600, y: 500, width: 200, height: 40), styleMask: .borderless, backing: .buffered, defer: false)
object_setClass(win, Bar.self)
win.styleMask.insert(.nonactivatingPanel)
win.hidesOnDeactivate = false
let prevents = NSSelectorFromString("_setPreventsActivation:")
if win.responds(to: prevents) { typealias F = @convention(c) (AnyObject, Selector, Bool) -> Void; unsafeBitCast(win.method(for: prevents), to: F.self)(win, prevents, true) }
win.level = .floating
let field = NSTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 40)); win.contentView = field
let helper = Helper(contentRect: NSRect(x: 0, y: 0, width: 1, height: 1), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
helper.alphaValue = 0; helper.level = .floating
app.finishLaunching()
let ways: [(String, () -> Void)] = [
  ("A sai e volta", { win.orderOut(nil); win.orderFrontRegardless() }),
  ("B sai e volta sem poder", { allowKey = false; win.orderOut(nil); win.orderFrontRegardless() }),
  ("C ajudante", { allowKey = false; helper.makeKeyAndOrderFront(nil); helper.orderOut(nil) }),
  ("D sai, 30 ms, volta", { allowKey = false; win.orderOut(nil); pump(0.03); win.orderFrontRegardless() }),
  ("E resignKey", { allowKey = false; win.resignKey() }),
  ("F ativa o app", { allowKey = false; NSRunningApplication(processIdentifier: editor())?.activate() }),
  ("G sai e fica fora", { win.orderOut(nil) }),
]
_ = NSWorkspace.shared.open(URL(fileURLWithPath: "/tmp/nota.txt")); pump(4)
for (name, give) in ways {
  for wait in [0.03, 0.06, 0.15, 0.4] {
    allowKey = true
    NSRunningApplication(processIdentifier: editor())?.activate(); pump(0.3)
    win.makeKeyAndOrderFront(nil); win.makeFirstResponder(field); pump(0.3)
    let had = "\(win.isKeyWindow)/\(focused())"
    let before = text()
    give(); pump(wait)
    let who = focused()
    key("x"); pump(0.4)
    let after = text()
    print("\(name), \(Int(wait * 1000)) ms: antes \(had), depois \(who), é chave \(win.isKeyWindow), chegou ao TextEdit: \(after != before), barra visível \(win.isVisible), frente \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "?")")
  }
}
