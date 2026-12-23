import SwiftUI
import WebKit
import AVFoundation
import UIKit

@main
struct LocalBoxMobileApp: App {
    init() {
        // Keep the WebView audio session configured for ordinary playback.
        // Background playback still needs on-device verification with the HTML player.
        do {
            try AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, options: [])
            try AVAudioSession.sharedInstance().setActive(true)
        } catch {
            NSLog("LocalBox audio session setup failed: %@", error.localizedDescription)
        }
    }

    var body: some Scene {
        WindowGroup {
            LocalBoxWebView()
                .ignoresSafeArea()
                .preferredColorScheme(.dark)
        }
    }
}

private struct LocalBoxWebView: UIViewRepresentable {
    func makeUIView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        configuration.allowsInlineMediaPlayback = true
        configuration.mediaTypesRequiringUserActionForPlayback = []

        let webView = WKWebView(frame: .zero, configuration: configuration)
        webView.isOpaque = false
        webView.backgroundColor = .black
        webView.scrollView.backgroundColor = .black
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.scrollView.contentInset = .zero
        webView.scrollView.bounces = false
        webView.allowsBackForwardNavigationGestures = false

        if let appURL = Bundle.main.url(forResource: "mobile", withExtension: "html") {
            webView.loadFileURL(
                appURL,
                allowingReadAccessTo: appURL.deletingLastPathComponent()
            )
        } else {
            let message = """
            <!doctype html>
            <html><meta name="viewport" content="width=device-width, initial-scale=1">
            <body style="margin:0;background:#101015;color:white;font:16px system-ui;padding:24px">
            <h2>LocalBox Mobile</h2>
            <p>The bundled mobile.html file could not be found.</p>
            </body></html>
            """
            webView.loadHTMLString(message, baseURL: nil)
        }

        return webView
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {
        // The page owns its navigation and playback state after initial load.
    }
}
