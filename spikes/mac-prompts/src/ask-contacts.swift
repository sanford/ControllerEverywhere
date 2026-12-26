// Asks for Contacts access, so macOS shows its permission prompt, then writes
// the answer to the file it's given. It never reads a contact.
import Contacts
import Foundation

let out = CommandLine.arguments[1]
CNContactStore().requestAccess(for: .contacts) { granted, _ in
    try? (granted ? "allowed" : "denied").write(toFile: out, atomically: true, encoding: .utf8)
    exit(0)
}
RunLoop.main.run()
