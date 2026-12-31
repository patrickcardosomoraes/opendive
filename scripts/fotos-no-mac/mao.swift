// Mouse e teclado para as fotos do app: mao click|drag|type|key ...
import CoreGraphics
import Foundation

let a = CommandLine.arguments
func n(_ i: Int) -> Double { Double(a[i]) ?? 0 }
func pause(_ s: Double) { Thread.sleep(forTimeInterval: s) }
func mouse(_ type: CGEventType, _ x: Double, _ y: Double) {
  CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)?.post(tap: .cghidEventTap)
}
switch a[1] {
case "move":
  mouse(.mouseMoved, n(2), n(3))
case "click":
  mouse(.mouseMoved, n(2), n(3)); pause(0.25)
  mouse(.leftMouseDown, n(2), n(3)); pause(0.06)
  mouse(.leftMouseUp, n(2), n(3))
case "drag":
  mouse(.mouseMoved, n(2), n(3)); pause(0.25)
  mouse(.leftMouseDown, n(2), n(3)); pause(0.1)
  for i in 1...30 {
    let t = Double(i) / 30
    mouse(.leftMouseDragged, n(2) + (n(4) - n(2)) * t, n(3) + (n(5) - n(3)) * t); pause(0.012)
  }
  pause(0.15); mouse(.leftMouseUp, n(4), n(5))
case "type":
  for c in a[2] {
    let units = Array(String(c).utf16)
    for down in [true, false] {
      let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
      e?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
      e?.post(tap: .cghidEventTap)
    }
    pause(0.012)
  }
case "key":
  for down in [true, false] {
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(n(2)), keyDown: down)?.post(tap: .cghidEventTap); pause(0.03)
  }
case "screen":
  let b = CGDisplayBounds(CGMainDisplayID()); print(Int(b.width), Int(b.height))
default: exit(2)
}
