// Prints a Switch 2 Pro's raw button bits as they change, straight from macOS,
// with no SDL and no mapping. Run pad-probe once first: it wakes the controller.
//   swiftc switch2-raw.swift -o ../target/switch2-raw && ../target/switch2-raw [seconds]
import Foundation
import IOKit.hid

let names = ["B", "A", "Y", "X", "R", "ZR", "+", "RStick", "Down", "Right", "Left", "Up",
             "L", "ZL", "-", "LStick", "Home", "Capture", "GR", "GL", "C", "?21", "?22", "?23"]
var reports = 0, before: UInt32 = 0, start = Date()
setvbuf(stdout, nil, _IOLBF, 0)

let manager = IOHIDManagerCreate(kCFAllocatorDefault, 0)
IOHIDManagerSetDeviceMatching(manager, ["VendorID": 0x57e, "ProductID": 0x2069] as CFDictionary)
IOHIDManagerRegisterInputReportCallback(manager, { _, _, _, _, id, p, length in
    guard id == 9, length >= 12 else { return }
    reports += 1
    let now = UInt32(p[3]) | UInt32(p[4]) << 8 | UInt32(p[5]) << 16
    guard now != before else { return }
    let bits = (0..<24).filter { now >> UInt32($0) & 1 == 1 }.map { "\(names[$0])(b\($0))" }
    print(String(format: "%8.3f  %02x %02x %02x  ", Date().timeIntervalSince(start), p[3], p[4], p[5])
        + (bits.isEmpty ? "-" : bits.joined(separator: " + ")))
    before = now
}, nil)
IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.defaultMode.rawValue)
guard IOHIDManagerOpen(manager, 0) == 0 else { print("couldn't open it"); exit(1) }
CFRunLoopRunInMode(.defaultMode, Double(CommandLine.arguments.dropFirst().first ?? "") ?? 60, false)
print("\(reports) reports" + (reports == 0 ? ": not awake or not connected; run pad-probe first" : ""))
