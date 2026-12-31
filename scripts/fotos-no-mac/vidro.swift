// Mostra os tipos de vidro do macOS lado a lado sobre uma cor: vidro COR. Imprime onde ficou cada um.
import AppKit

let colors: [String: NSColor] = ["preto": .black, "branco": .white, "cor": NSColor(srgbRed: 1, green: 0.35, blue: 0.2, alpha: 1)]
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let screen = NSScreen.main!.frame
let back = NSWindow(contentRect: screen, styleMask: .borderless, backing: .buffered, defer: false)
back.backgroundColor = colors[CommandLine.arguments[1]]!
back.level = .floating
back.orderFrontRegardless()
print("macOS \(ProcessInfo.processInfo.operatingSystemVersionString), reduzir transparência: \(NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)")
let materials: [(String, NSVisualEffectView.Material)] = [
  ("popover", .popover), ("menu", .menu), ("hud", .hudWindow), ("sidebar", .sidebar), ("fullScreenUI", .fullScreenUI),
  ("underWindow", .underWindowBackground), ("header", .headerView), ("toolTip", .toolTip),
]
var keep: [NSWindow] = []
func show(_ name: String, _ look: String, _ view: NSView, _ col: Int, _ row: Int) {
  let (x, y, w, h) = (120.0 + Double(col) * 180, 110.0 + Double(row) * 62, 150.0, 50.0)
  let win = NSWindow(contentRect: NSRect(x: x, y: screen.height - y - h, width: w, height: h), styleMask: .borderless, backing: .buffered, defer: false)
  win.isOpaque = false
  win.backgroundColor = .clear
  win.level = .statusBar
  win.appearance = NSAppearance(named: look == "escuro" ? .darkAqua : .aqua)
  view.frame = NSRect(x: 0, y: 0, width: w, height: h)
  win.contentView = view
  win.orderFrontRegardless()
  keep.append(win)
  print("PONTO \(name) \(look) \(Int(x + 50)) \(Int(y + 15))")
}
for (col, look) in ["claro", "escuro"].enumerated() {
  for (row, (name, material)) in materials.enumerated() {
    let v = NSVisualEffectView()
    v.material = material
    v.blendingMode = .behindWindow
    v.state = .active
    show(name, look, v, col, row)
  }
  if let type = NSClassFromString("NSGlassEffectView") as? NSView.Type {
    show("liquid", look, type.init(), col, materials.count)
  }
}
fflush(stdout)
RunLoop.main.run(until: Date().addingTimeInterval(6))
