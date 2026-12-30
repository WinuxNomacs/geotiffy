// Clicks at a point of the screen, in points, as a real mouse does: Accessibility's own click does not reach the map.
// Clicks only on a window of the process: another program's question may have come up over it (a firewall's, say), and must not be answered.
// Usage: swift click-macos.swift <pid> <x> <y>
import ApplicationServices
import Foundation

let arguments = CommandLine.arguments
let point = CGPoint(x: Double(arguments[2])!, y: Double(arguments[3])!)
// What a click there would reach. The list of windows does not tell: the Dock has unseen ones over the whole screen.
var element: AXUIElement?
var owner: pid_t = 0
AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &element)
if let element { AXUIElementGetPid(element, &owner) }
guard owner == pid_t(arguments[1])! else {
    print("FAILED: not clicked, process \(owner) is over the window there")
    exit(1)
}
for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: .left)!.post(tap: .cghidEventTap)
    usleep(80_000)
}
