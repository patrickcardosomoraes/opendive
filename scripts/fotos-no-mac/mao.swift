// Mouse, teclado e olhos para usar o app em um Mac de teste: mao click|drag|type|key|texts|stats ...
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import ImageIO

let a = CommandLine.arguments
func n(_ i: Int) -> Double { Double(a[i]) ?? 0 }
func pause(_ s: Double) { Thread.sleep(forTimeInterval: s) }
func mouse(_ type: CGEventType, _ x: Double, _ y: Double) {
  let e = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)
  // Um mouse de verdade diz que é o primeiro clique, e não um duplo.
  if type != .mouseMoved { e?.setIntegerValueField(.mouseEventClickState, value: 1) }
  e?.post(tap: .cghidEventTap)
}

func read(_ el: AXUIElement, _ name: String) -> CFTypeRef? {
  var v: CFTypeRef?
  return AXUIElementCopyAttributeValue(el, name as CFString, &v) == .success ? v : nil
}
/// Uma linha por texto: x y largura altura papel texto.
func texts(_ el: AXUIElement, _ depth: Int) {
  if depth > 40 { return }
  var at = CGPoint.zero, size = CGSize.zero
  if let p = read(el, "AXPosition") { AXValueGetValue(p as! AXValue, .cgPoint, &at) }
  if let s = read(el, "AXSize") { AXValueGetValue(s as! AXValue, .cgSize, &size) }
  let role = read(el, "AXRole") as? String ?? "?"
  for name in ["AXTitle", "AXValue", "AXDescription", "AXPlaceholderValue"] {
    if let t = read(el, name) as? String, !t.isEmpty {
      print(Int(at.x), Int(at.y), Int(size.width), Int(size.height), role, t.replacingOccurrences(of: "\n", with: " "))
      break
    }
  }
  for child in read(el, "AXChildren") as? [AXUIElement] ?? [] { texts(child, depth + 1) }
}
/// Média e variação de cor de um pedaço da foto, e o contraste do texto do app sobre ele.
func stats(_ file: String, _ r: CGRect, _ ink: [Double]) {
  guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: file) as CFURL, nil),
    let img = CGImageSourceCreateImageAtIndex(src, 0, nil)
  else { print("sem foto"); return }
  let k = Double(img.width) / CGDisplayBounds(CGMainDisplayID()).width
  let box = CGRect(x: r.minX * k, y: r.minY * k, width: r.width * k, height: r.height * k).integral
  guard let cut = img.cropping(to: box) else { print("fora da foto"); return }
  let (w, h) = (cut.width, cut.height)
  var px = [UInt8](repeating: 0, count: w * h * 4)
  let ctx = CGContext(
    data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
  ctx.draw(cut, in: CGRect(x: 0, y: 0, width: w, height: h))
  func light(_ c: [Double]) -> Double {
    let l = c.map { v -> Double in let s = v / 255; return s <= 0.04045 ? s / 12.92 : pow((s + 0.055) / 1.055, 2.4) }
    return 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
  }
  var sum = [0.0, 0.0, 0.0], sq = 0.0, contrasts: [Double] = []
  for i in 0..<(w * h) {
    let c = (0..<3).map { Double(px[i * 4 + $0]) }
    for j in 0..<3 { sum[j] += c[j] }
    let g = (c[0] + c[1] + c[2]) / 3
    sq += g * g
    let (p, q) = (light(c), light(ink))
    contrasts.append((max(p, q) + 0.05) / (min(p, q) + 0.05))
  }
  let n = Double(w * h), mean = sum.map { $0 / n }, gray = mean.reduce(0, +) / 3
  // Um décimo fica de fora: é a beirada de letras e botões que caíram no pedaço.
  let worst = contrasts.sorted()[contrasts.count / 10]
  print(String(format: "cor %.0f %.0f %.0f, variação %.1f, pior contraste do texto %.1f", mean[0], mean[1], mean[2], max(0, sq / n - gray * gray).squareRoot(), worst))
}

switch a[1] {
case "texts":
  let app = AXUIElementCreateApplication(pid_t(n(2)))
  AXUIElementSetMessagingTimeout(app, 5)
  for w in read(app, "AXWindows") as? [AXUIElement] ?? [] { texts(w, 0) }
case "stats":
  stats(a[2], CGRect(x: n(3), y: n(4), width: n(5), height: n(6)), a[7] == "escuro" ? [237, 243, 250] : [11, 26, 43])
case "move":
  mouse(.mouseMoved, n(2), n(3))
case "click":
  mouse(.mouseMoved, n(2), n(3)); pause(0.25)
  mouse(.leftMouseDown, n(2), n(3)); pause(0.06)
  mouse(.leftMouseUp, n(2), n(3))
case "cmd":
  // Command com a tecla deste código: 8 é C, 123 é a seta para a esquerda.
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(n(2)), keyDown: down)
    e?.flags = .maskCommand; e?.post(tap: .cghidEventTap); pause(0.04)
  }
  CGEvent(keyboardEventSource: nil, virtualKey: 55, keyDown: false)?.post(tap: .cghidEventTap)
case "drag":
  mouse(.mouseMoved, n(2), n(3)); pause(0.25)
  mouse(.leftMouseDown, n(2), n(3)); pause(0.1)
  for i in 1...30 {
    let t = Double(i) / 30
    mouse(.leftMouseDragged, n(2) + (n(4) - n(2)) * t, n(3) + (n(5) - n(3)) * t); pause(0.012)
  }
  pause(0.15); mouse(.leftMouseUp, n(4), n(5))
case "type":
  // Como num teclado: cada letra tem a sua tecla. Com o mesmo número em todas, duas letras parecem uma só apertada.
  let teclas: [Character: CGKeyCode] = ["a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
    "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "9": 25, "7": 26, "8": 28, "0": 29, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, ",": 43, "n": 45, "m": 46, ".": 47, " ": 49]
  let real = ProcessInfo.processInfo.environment["OD_MAO"] != nil
  if let t = ProcessInfo.processInfo.environment["OD_HORA"] { let f = fopen(t, "a")!; fputs(String(format: "%.3f %@\n", Date().timeIntervalSince1970, a[2]), f); fclose(f) }
  for c in a[2] {
    let units = Array(String(c).utf16)
    for down in [true, false] {
      let e = CGEvent(keyboardEventSource: nil, virtualKey: real ? teclas[c] ?? 50 : 0, keyDown: down)
      e?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
      e?.post(tap: .cghidEventTap)
    }
    pause(0.012)
  }
case "key":
  for down in [true, false] {
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(n(2)), keyDown: down)?.post(tap: .cghidEventTap); pause(0.03)
  }
case "combo":
  // combo TECLA command shift ...
  // As teclas de apoio descem e sobem como num teclado. Só com as marcas no evento, o Mac as dá por apertadas.
  let held: [(String, Int, CGEventFlags)] = [("command", 55, .maskCommand), ("shift", 56, .maskShift)].filter { a.contains($0.0) }
  var flags: CGEventFlags = []
  func send(_ key: Int, _ down: Bool) {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down)
    e?.flags = flags; e?.post(tap: .cghidEventTap); pause(0.04)
  }
  for (_, key, flag) in held { flags.insert(flag); send(key, true) }
  send(Int(n(2)), true); send(Int(n(2)), false)
  for (_, key, flag) in held.reversed() { flags.remove(flag); send(key, false) }
case "field":
  // field PID: o que está escrito no campo com o teclado, no app.
  if let f = read(AXUIElementCreateApplication(pid_t(n(2))), "AXFocusedUIElement") { print(read(f as! AXUIElement, "AXValue") as? String ?? "") }
case "screens":
  var ids = [CGDirectDisplayID](repeating: 0, count: 8), count: UInt32 = 0
  CGGetActiveDisplayList(8, &ids, &count)
  for id in ids.prefix(Int(count)) { let b = CGDisplayBounds(id); print(Int(b.minX), Int(b.minY), Int(b.width), Int(b.height)) }
case "windows":
  // Os apps com janela comum na tela.
  let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
  print(all.filter { ($0["kCGWindowLayer"] as? Int) == 0 }.map { "\($0["kCGWindowOwnerName"] ?? "?")" }.joined(separator: ", "))
case "held":
  // Command, shift, option e control que o Mac acredita estarem apertados.
  let f = CGEventSource.flagsState(.combinedSessionState)
  print([(CGEventFlags.maskCommand, "command"), (.maskShift, "shift"), (.maskAlternate, "option"), (.maskControl, "control")]
    .filter { f.contains($0.0) }.map { $0.1 }.joined(separator: " "))
case "who":
  // As janelas sob o ponto, da frente para trás, e com quem está o teclado.
  let here = CGPoint(x: n(2), y: n(3))
  for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? [] {
    guard let b = w["kCGWindowBounds"] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b), r.contains(here) else { continue }
    print("   sob o ponto:", w["kCGWindowOwnerName"] ?? "?", "camada", w["kCGWindowLayer"] ?? "?", "alfa", w["kCGWindowAlpha"] ?? "?", Int(r.minX), Int(r.minY), Int(r.width), Int(r.height))
  }
  let all = AXUIElementCreateSystemWide()
  if let f = read(all, "AXFocusedApplication") { print("   teclado:", read(f as! AXUIElement, "AXTitle") as? String ?? "?") } else { print("   teclado: ninguém") }
  if let f = read(all, "AXFocusedUIElement") { print("   foco:", read(f as! AXUIElement, "AXRole") as? String ?? "?") }
case "watch":
  // Anota cada troca do app da frente, do lugar do mouse e da área de transferência, até ser encerrado.
  var last = ""
  while true {
    RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
    let m = CGEvent(source: nil)!.location
    let now = "\(NSWorkspace.shared.frontmostApplication?.localizedName ?? "?") | mouse \(Int(m.x)),\(Int(m.y)) | cópia \(NSPasteboard.general.changeCount)"
    if now != last { print(String(format: "%.3f", Date().timeIntervalSince1970), now); fflush(stdout); last = now }
  }
case "frame":
  // frame PID x y largura altura: põe a primeira janela do app neste lugar.
  if let w = (read(AXUIElementCreateApplication(pid_t(n(2))), "AXWindows") as? [AXUIElement])?.first {
    var p = CGPoint(x: n(3), y: n(4)), s = CGSize(width: n(5), height: n(6))
    AXUIElementSetAttributeValue(w, "AXPosition" as CFString, AXValueCreate(.cgPoint, &p)!)
    AXUIElementSetAttributeValue(w, "AXSize" as CFString, AXValueCreate(.cgSize, &s)!)
  }
case "screen":
  let b = CGDisplayBounds(CGMainDisplayID()); print(Int(b.width), Int(b.height))
default: exit(2)
}
