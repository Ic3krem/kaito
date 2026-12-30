// Moves the mouse and types for tools/mac-shot.sh. Points from the top left of the main screen.
// move X Y | click X Y | right X Y | drag X1 Y1 X2 Y2 | type TEXT | key CODE [cmd|ctrlopt] | size | window PID (left top right bottom of its ordinary window)
import CoreGraphics
import Foundation

let a = CommandLine.arguments
func n(_ i: Int) -> Double { Double(a[i])! }
func at(_ i: Int) -> CGPoint { CGPoint(x: n(i), y: n(i + 1)) }
func nap(_ s: Double) { Thread.sleep(forTimeInterval: s) }
func mouse(_ t: CGEventType, _ p: CGPoint) {
    let e = CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: t == .rightMouseDown || t == .rightMouseUp ? .right : .left)!
    e.flags = []
    e.post(tap: .cghidEventTap)
    nap(0.03)
}
func glide(_ from: CGPoint, _ to: CGPoint, _ t: CGEventType) {
    for i in 1...15 { let k = Double(i) / 15; mouse(t, CGPoint(x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k)) }
}
func here() -> CGPoint { CGEvent(source: nil)!.location }
func key(_ code: CGKeyCode, _ flags: CGEventFlags = [], _ text: String? = nil) {
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        e.flags = flags
        if let t = text { let u = Array(t.utf16); e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u) }
        e.post(tap: .cghidEventTap)
        nap(0.03)
    }
}
switch a[1] {
case "move": glide(here(), at(2), .mouseMoved)
case "click": glide(here(), at(2), .mouseMoved); mouse(.leftMouseDown, at(2)); mouse(.leftMouseUp, at(2))
case "right": glide(here(), at(2), .mouseMoved); mouse(.rightMouseDown, at(2)); mouse(.rightMouseUp, at(2))
case "drag": glide(here(), at(2), .mouseMoved); mouse(.leftMouseDown, at(2)); glide(at(2), at(4), .leftMouseDragged); mouse(.leftMouseUp, at(4))
case "type": for c in a[2] { key(0, [], String(c)) }
case "key": key(CGKeyCode(a[2])!, a.count < 4 ? [] : a[3] == "cmd" ? .maskCommand : [.maskControl, .maskAlternate])
case "size": let b = CGDisplayBounds(CGMainDisplayID()); print(Int(b.width), Int(b.height))
case "window":
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    for w in all where w[kCGWindowOwnerPID as String] as? Int == Int(a[2]) && w[kCGWindowLayer as String] as? Int == 0 {
        let b = CGRect(dictionaryRepresentation: w[kCGWindowBounds as String] as! CFDictionary)!
        print(Int(b.minX), Int(b.minY), Int(b.maxX), Int(b.maxY)); exit(0)
    }
    exit(1)
default: fatalError("unknown: \(a[1])")
}
