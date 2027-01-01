import ApplicationServices
import Foundation
func read(_ el: AXUIElement, _ name: String) -> CFTypeRef? {
  var v: CFTypeRef?
  return AXUIElementCopyAttributeValue(el, name as CFString, &v) == .success ? v : nil
}
func walk(_ el: AXUIElement, _ depth: Int) {
  if depth > 24 { return }
  let t = ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXIdentifier", "AXHelp"].map { (read(el, $0) as? String ?? "").prefix(50) }
  var names: CFArray?; AXUIElementCopyActionNames(el, &names)
  let acts = (names as? [String] ?? []).filter { $0 != "AXScrollToVisible" && $0 != "AXShowMenu" }.joined(separator: ",")
  print(String(repeating: " ", count: depth) + "\(t[0])/\(t[1]) T=\(t[2]) D=\(t[3]) V=\(t[4]) I=\(t[5]) A=\(acts)")
  for c in read(el, "AXChildren") as? [AXUIElement] ?? [] { walk(c, depth + 1) }
}
let app = AXUIElementCreateApplication(pid_t(CommandLine.arguments[1])!)
for w in read(app, "AXWindows") as? [AXUIElement] ?? [] { walk(w, 0) }
