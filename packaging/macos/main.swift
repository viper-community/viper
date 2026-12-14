// Finder host for the same React launcher as Windows. Only the bundled main
// document gets the native bridge. Mod settings frames use the React RPC API.
import AppKit
import WebKit

final class Launcher: NSObject, NSApplicationDelegate, WKScriptMessageHandler, WKNavigationDelegate, WKUIDelegate {
    private var window: NSWindow!
    private var web: WKWebView!
    private let backend = Process()
    private let input = Pipe()
    private let output = Pipe()
    private let writer = DispatchQueue(label: "community.viper.input")
    private var quitting = false
    private var loaded = false
    private var ready = false
    private let checkingPage = CommandLine.arguments.dropFirst().first == "--self-test-ui"

    func applicationDidFinishLaunching(_ notification: Notification) {
        let menu = NSMenu()
        let app = NSMenu()
        app.addItem(withTitle: "Quit VIper", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let appItem = NSMenuItem()
        menu.addItem(appItem)
        appItem.submenu = app
        let edit = NSMenu(title: "Edit")
        for (label, key) in [("Undo","z"), ("Cut","x"), ("Copy","c"), ("Paste","v"), ("Select All","a")] {
            let name = key == "a" ? "selectAll" : label.lowercased()
            edit.addItem(withTitle: label, action: NSSelectorFromString(name + ":"), keyEquivalent: key)
        }
        let editItem = NSMenuItem()
        menu.addItem(editItem)
        editItem.submenu = edit
        NSApp.mainMenu = menu

        let config = WKWebViewConfiguration()
        if checkingPage { config.websiteDataStore = .nonPersistent() }
        config.userContentController.add(self, name: "viper")
        config.userContentController.addUserScript(WKUserScript(source: """
            window.ipc = { postMessage: body => window.webkit.messageHandlers.viper.postMessage(body) };
            window.__VIPER_STATE__ = {winmac:null, version:"", steps:[], progress:0, status:"",
                choosing:false, failed:false, runtimes:[], storeMods:[], installedMods:[], gameDir:null};
            """, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.uiDelegate = self
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1180, height: 790),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "VIper"
        window.minSize = NSSize(width: 880, height: 580)
        window.contentView = web
        window.center()
        if checkingPage {
            window.setFrameOrigin(NSPoint(x: -32000, y: -32000))
            window.orderFront(nil)
        } else {
            window.setFrameAutosaveName("VIper")
            window.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        }
        let seconds = checkingPage ? CommandLine.arguments.dropFirst(2).first.flatMap(Int.init) ?? 15 : 15
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(max(1, min(seconds, 300)))) {
            if !self.ready && !self.quitting {
                self.fail("The VIper page did not finish loading. Rebuild or replace VIper.app.")
            }
        }
        do {
            let html = try String(contentsOf: Bundle.main.resourceURL!.appendingPathComponent("index.html"), encoding: .utf8)
            if checkingPage {
                web.loadHTMLString(html, baseURL: nil)
                return
            }
            backend.executableURL = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("viper")
            backend.arguments = ["--desktop"]
            var env = ProcessInfo.processInfo.environment
            env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + NSHomeDirectory() + "/.cargo/bin:" + (env["PATH"] ?? "/usr/bin:/bin")
            if env["VIPER_LANGUAGE"] == nil { env["VIPER_LANGUAGE"] = Locale.preferredLanguages.first }
            backend.environment = env
            backend.standardInput = input
            backend.standardOutput = output
            backend.terminationHandler = { _ in
                DispatchQueue.main.async {
                    if !self.quitting { self.fail("The VIper launcher process stopped. Reopen VIper.") }
                }
            }
            try backend.run()
            let reader = output.fileHandleForReading
            DispatchQueue.global().async { self.readReplies(reader) }
            web.loadHTMLString(html, baseURL: nil)
        } catch { fail(error.localizedDescription) }
    }

    private func fail(_ reason: String) {
        if checkingPage {
            FileHandle.standardError.write(Data("self-test-ui failed: \(reason)\n".utf8))
            exit(1)
        }
        guard !quitting else { return }
        quitting = true
        let alert = NSAlert()
        alert.messageText = reason
        alert.runModal()
        NSApp.terminate(nil)
    }

    nonisolated private func readReplies(_ pipe: FileHandle) {
        var data = Data()
        while true {
            let block = pipe.availableData
            if block.isEmpty { return }
            data.append(block)
            while let end = data.firstIndex(of: 10) {
                let line = data[..<end]
                defer { data.removeSubrange(...end) }
                guard line.starts(with: "VIPER ".utf8),
                      let packet = try? JSONSerialization.jsonObject(with: Data(line.dropFirst(6))) as? [String: Any] else { continue }
                DispatchQueue.main.async {
                    self.web.callAsyncJavaScript("""
                        if (packet.state) {
                            window.__VIPER_STATE__ = packet.state;
                            window.__viperUpdate?.(packet.state);
                        }
                        if (packet.reply) window.__viperModReply?.(...packet.reply);
                        """, arguments: ["packet": packet], in: nil, in: .page, completionHandler: nil)
                }
            }
        }
    }

    private func pick(_ prompt: String, folders: Bool = false, files: Bool = true) -> String? {
        let panel = NSOpenPanel()
        panel.message = prompt
        panel.canChooseDirectories = folders
        panel.canChooseFiles = files
        panel.allowsMultipleSelection = false
        return panel.runModal() == .OK ? panel.url?.path : nil
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let body = message.body as? String,
              var request = try? JSONSerialization.jsonObject(with: Data(body.utf8)) as? [String: Any],
              let kind = request["type"] as? String else { return }
        if kind == "ready" {
            ready = true
            if checkingPage {
                let version = Bundle.main.object(forInfoDictionaryKey: "VIperVersion") as? String ?? ""
                print("viper self-test-ui ok \(version) (WKWebView)")
                exit(0)
            }
        }
        if checkingPage { return }
        switch kind {
        case "close": NSApp.terminate(nil); return
        case "copy_text":
            if let text = request["text"] as? String {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
            return
        case "open_url":
            if let raw = request["url"] as? String, let url = URL(string: raw),
               ["https", "http"].contains(url.scheme?.lowercased() ?? "") { NSWorkspace.shared.open(url) }
            return
        case "import_winmac":
            guard let data = UserDefaults(suiteName: "com.sahib453.winmac.launcher")?.data(forKey: "settings"),
                  let settings = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                let alert = NSAlert()
                alert.messageText = "Save your choices in WinMac.app first."
                alert.runModal()
                return
            }
            request = ["type": "winmac_settings", "settings": settings]
        case "pick_winmac":
            guard let path = pick("Select WinMac.app or its folder", folders: true) else { return }
            request = ["type": "winmac_path", "path": path]
        case "pick_game_exe", "pick_game_folder":
            guard let path = pick("Select the original game executable or its folder", folders: true) else { return }
            request = ["type": "game_path", "path": path]
        case "browse_import_saves":
            guard let path = pick("Select saves to import", folders: true, files: false) else { return }
            let confirm = NSAlert()
            confirm.messageText = "Import saves from \(path)?"
            confirm.informativeText = "VIper backs up replaced saves. Close the game first."
            confirm.addButton(withTitle: "Import")
            confirm.addButton(withTitle: "Cancel")
            guard confirm.runModal() == .alertFirstButtonReturn else { return }
            request = ["type": "import_saves", "source_path": path]
        case "pick_file":
            guard let target = request["target"] as? String, let path = pick("Choose a file") else { return }
            web.callAsyncJavaScript("window.__viperFilePicked?.(target, path)",
                arguments: ["target": target, "path": path], in: nil, in: .page, completionHandler: nil)
            return
        case "mod_import_file":
            request["selected"] = pick("Choose a GLB model")
        case "winmac_path", "winmac_settings", "import_saves": return // Only via the native picker above.
        default: break
        }
        guard var data = try? JSONSerialization.data(withJSONObject: request) else { return }
        data.append(10)
        let line = data
        let pipe = input.fileHandleForWriting
        writer.async { try? pipe.write(contentsOf: line) }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.targetFrame?.isMainFrame == true && !loaded && action.request.url?.scheme == "about" {
            loaded = true
            decisionHandler(.allow)
        } else if action.targetFrame?.isMainFrame == false && action.request.url?.scheme == "about" {
            decisionHandler(.allow)
        } else {
            decisionHandler(.cancel)
        }
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (Bool) -> Void) {
        let alert = NSAlert()
        alert.messageText = message
        alert.addButton(withTitle: "OK")
        alert.addButton(withTitle: "Cancel")
        completionHandler(alert.runModal() == .alertFirstButtonReturn)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        fail("The launcher page stopped. Reopen VIper to continue.")
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        fail(error.localizedDescription)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationWillTerminate(_ notification: Notification) {
        quitting = true
        try? input.fileHandleForWriting.close()
    }
}

let app = NSApplication.shared
let launcher = Launcher()
app.delegate = launcher
app.setActivationPolicy(CommandLine.arguments.dropFirst().first == "--self-test-ui" ? .accessory : .regular)
app.run()
