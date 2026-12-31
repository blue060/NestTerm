import Cocoa
import WebKit

// Use an ephemeral WebKit profile, isolated from the installed client.
final class Report: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let text = message.body as? String ?? "invalid result"
        print(text)
        exit(text.hasPrefix("PASS") ? 0 : 1)
    }
}
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let config = WKWebViewConfiguration()
if #available(macOS 14.0, *) { config.preferences.inactiveSchedulingPolicy = .none }
config.websiteDataStore = .nonPersistent()
config.userContentController.add(Report(), name: "result")
config.userContentController.addUserScript(WKUserScript(
    source: try String(contentsOfFile:"tests/webkit.js", encoding:.utf8).replacingOccurrences(of:"__VIDEO16__",with:Data(contentsOf:URL(fileURLWithPath:"tests/silent16.mp4")).base64EncodedString()),
    injectionTime:.atDocumentStart, forMainFrameOnly:true))
let window = NSWindow(contentRect:NSRect(x:40,y:60,width:1080,height:690),
                      styleMask:[.titled,.resizable], backing:.buffered, defer:false)
window.title = "NestTerm · 隔离压力测试"
let web = WKWebView(frame:window.contentView!.bounds,configuration:config)
window.contentView = web
// Keep the short foreground benchmark visible to avoid background timer throttling.
window.level = .floating
window.orderFrontRegardless()
web.load(URLRequest(url:URL(string:CommandLine.arguments[1])!))
DispatchQueue.main.asyncAfter(deadline:.now()+60) {print("WebKit timeout");exit(2)}
app.run()
