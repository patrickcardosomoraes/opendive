// olhos NOME: o que o app diz ser a janela em foco, a cada 60 ms por 2,5 s
import AppKit
func read(_ el: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(el, n as CFString, &v) == .success ? v : nil }
func say(_ w: CFTypeRef?) -> String {
  guard let w = w else { return "nada" }
  let e = w as! AXUIElement
  return "\(read(e, "AXRole") as? String ?? "?")/\(read(e, "AXSubrole") as? String ?? "-") \"\(read(e, "AXTitle") as? String ?? "")\" filhos \((read(e, "AXChildren") as? [AnyObject])?.count ?? 0)"
}
let pid = NSRunningApplication.runningApplications(withBundleIdentifier: CommandLine.arguments[1]).first!.processIdentifier
let app = AXUIElementCreateApplication(pid); let t0 = Date(); var last = ""
while Date().timeIntervalSince(t0) < 2.5 {
  RunLoop.main.run(until: Date().addingTimeInterval(0.02))
  let front = NSWorkspace.shared.frontmostApplication?.localizedName ?? "?"
  let windows = (read(app, "AXWindows") as? [AXUIElement] ?? []).map { say($0) }.joined(separator: " ; ")
  let now = "frente \(front) | foco \(say(read(app, "AXFocusedWindow"))) | principal \(say(read(app, "AXMainWindow"))) | janelas \(windows)"
  if now != last { print(Int(Date().timeIntervalSince(t0) * 1000), now); last = now }
  usleep(40000)
}
