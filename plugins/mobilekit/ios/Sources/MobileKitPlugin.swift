import AVFoundation
import StoreKit
import SwiftRs
import Tauri
import UIKit
import WebKit

class BannerArgs: Decodable {
  let adUnitId: String
  let background: String?
}

class BarsArgs: Decodable {
  let dark: Bool
}

class AwakeArgs: Decodable {
  let on: Bool
}

class SpeakArgs: Decodable {
  let text: String
  let id: String
  let rate: Double?
  let lang: String?
  let flush: Bool?
}

struct DeviceInfo: Encodable {
  let sdk: Int
  let model: String
}

struct Utterance: Encodable {
  let id: String
}

struct Layout: Encodable {
  let top: Double
  let bottom: Double
  let banner: Double
}

/// Native helpers for the app's web screens: AdMob bottom banner, safe-area
/// layout, keep-awake and reading aloud.
///
/// Google's ads SDK ships as a binary xcframework, which only the app target can
/// link, so the banner itself lives in the app (`src-tauri/ios-native`, class
/// `AppBannerProvider`) and this plugin calls it through the Objective-C runtime.
class MobileKitPlugin: Plugin {
  weak var webView: WKWebView?
  var bannerHeight: Double = 0
  var bannerShown = false

  @objc public override func load(webview: WKWebView) {
    self.webView = webview
  }

  private func layout() -> Layout {
    let insets = webView?.window?.safeAreaInsets ?? .zero
    return Layout(
      top: Double(insets.top),
      bottom: Double(insets.bottom),
      banner: bannerShown ? bannerHeight : 0)
  }

  private func sendLayout() {
    try? trigger("layout", data: layout())
  }

  private func bannerProvider() -> AnyObject? {
    return NSClassFromString("AppBannerProvider")
  }

  @objc public func getLayout(_ invoke: Invoke) {
    DispatchQueue.main.async { invoke.resolve(self.layout()) }
  }

  @objc public func showBanner(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BannerArgs.self)
    DispatchQueue.main.async {
      guard let webView = self.webView, let host = webView.superview else {
        invoke.reject("The app view is not ready yet")
        return
      }
      guard let provider = self.bannerProvider() else {
        invoke.reject("Ads are not set up in this build (run scripts/ios-add-admob.rb)")
        return
      }
      let options = NSMutableDictionary()
      options["adUnitId"] = args.adUnitId
      options["host"] = host
      if let vc = self.manager.viewController { options["root"] = vc }
      if let hex = args.background, let color = UIColor(hex: hex) { options["background"] = color }
      let result = provider.perform(NSSelectorFromString("show:"), with: options)
      let height = (result?.takeUnretainedValue() as? NSNumber)?.doubleValue ?? 0
      self.bannerHeight = height
      self.bannerShown = height > 0
      self.sendLayout()
      invoke.resolve(self.layout())
    }
  }

  @objc public func hideBanner(_ invoke: Invoke) {
    DispatchQueue.main.async {
      _ = self.bannerProvider()?.perform(NSSelectorFromString("hide"))
      self.bannerShown = false
      self.sendLayout()
      invoke.resolve(self.layout())
    }
  }

  /// Status bar text colour follows the view controller; dark screens want light text.
  @objc public func setSystemBars(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BarsArgs.self)
    DispatchQueue.main.async {
      self.manager.viewController?.overrideUserInterfaceStyle = args.dark ? .dark : .light
      self.manager.viewController?.setNeedsStatusBarAppearanceUpdate()
      invoke.resolve()
    }
  }

  /// The App Store's rating prompt. Apple decides whether it appears (at most three
  /// times a year per person), so this always resolves, shown or not.
  @objc public func requestReview(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      if let scene = UIApplication.shared.connectedScenes
        .first(where: { $0.activationState == .foregroundActive }) as? UIWindowScene
      {
        if #available(iOS 16.0, *) {
          AppStore.requestReview(in: scene)
        } else {
          SKStoreReviewController.requestReview(in: scene)
        }
      }
      invoke.resolve()
    }
  }

  @objc public func keepAwake(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AwakeArgs.self)
    DispatchQueue.main.async {
      UIApplication.shared.isIdleTimerDisabled = args.on
      invoke.resolve()
    }
  }

  @objc public func deviceInfo(_ invoke: Invoke) {
    invoke.resolve(DeviceInfo(sdk: 0, model: UIDevice.current.model))
  }

  // MARK: Read aloud

  let speech = AVSpeechSynthesizer()
  var utteranceIds: [ObjectIdentifier: String] = [:]

  @objc public func ttsSpeak(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SpeakArgs.self)
    DispatchQueue.main.async {
      if self.speech.delegate == nil { self.speech.delegate = self }
      try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio, options: [])
      try? AVAudioSession.sharedInstance().setActive(true)
      if args.flush == true { self.speech.stopSpeaking(at: .immediate) }
      let u = AVSpeechUtterance(string: args.text)
      u.rate = Float(min(max((args.rate ?? 1.0) * Double(AVSpeechUtteranceDefaultSpeechRate), Double(AVSpeechUtteranceMinimumSpeechRate)), Double(AVSpeechUtteranceMaximumSpeechRate)))
      if let lang = args.lang, !lang.isEmpty { u.voice = AVSpeechSynthesisVoice(language: lang) }
      self.utteranceIds[ObjectIdentifier(u)] = args.id
      self.speech.speak(u)
      invoke.resolve()
    }
  }

  @objc public func ttsStop(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.speech.stopSpeaking(at: .immediate)
      self.utteranceIds.removeAll()
      invoke.resolve()
    }
  }
}

extension MobileKitPlugin: AVSpeechSynthesizerDelegate {
  func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) {
    if let id = utteranceIds[ObjectIdentifier(utterance)] { try? trigger("ttsStart", data: Utterance(id: id)) }
  }

  func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
    if let id = utteranceIds.removeValue(forKey: ObjectIdentifier(utterance)) {
      try? trigger("ttsDone", data: Utterance(id: id))
    }
  }

  func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
    utteranceIds.removeValue(forKey: ObjectIdentifier(utterance))
  }
}

extension UIColor {
  convenience init?(hex: String) {
    var s = hex.trimmingCharacters(in: .whitespaces)
    if s.hasPrefix("#") { s.removeFirst() }
    guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
    self.init(
      red: CGFloat((v >> 16) & 0xFF) / 255,
      green: CGFloat((v >> 8) & 0xFF) / 255,
      blue: CGFloat(v & 0xFF) / 255,
      alpha: 1)
  }
}

@_cdecl("init_plugin_mobilekit")
func initPlugin() -> Plugin {
  return MobileKitPlugin()
}
