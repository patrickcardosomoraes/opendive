// arvore PID [atributo] : pede a página ao app e mostra o que ele descreve, segundo a segundo
import AppKit
import ApplicationServices
let pid = pid_t(CommandLine.arguments[1])!, app = AXUIElementCreateApplication(pid)
AXUIElementSetMessagingTimeout(app, 2)
func get(_ e: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, n as CFString, &v) == .success ? v : nil }
func kids(_ e: AXUIElement) -> [AXUIElement] { get(e, "AXChildren") as? [AXUIElement] ?? [] }
func count(_ e: AXUIElement, _ d: Int = 0) -> (Int, [String]) { var n = 1, roles = [get(e, "AXRole") as? String ?? "?"]; if d > 30 { return (n, roles) }
  for k in kids(e) { let (m, r) = count(k, d + 1); n += m; roles += r }; return (n, roles) }
func look(_ when: String) { let ws = get(app, "AXWindows") as? [AXUIElement] ?? []
  for w in ws { let (n, r) = count(w); print("  \(when): \(n) itens: \(r.prefix(14).joined(separator: " "))") }; if ws.isEmpty { print("  \(when): nenhuma janela") } }
look("antes")
for a in CommandLine.arguments.dropFirst(2) { print("  \(a) = \(AXUIElementSetAttributeValue(app, a as CFString, kCFBooleanTrue).rawValue)") }
for i in 1...5 { RunLoop.current.run(until: Date(timeIntervalSinceNow: 1)); look("\(i) s") }
