import SwiftUI
import UIKit

// A SwiftUI overlay on the tabs sits behind sheets. Keep a single non-key
// surface per shell in the same scene, below system alerts and keyboards.
struct ToastPresenter: UIViewRepresentable {
    let model: AppModel
    @Environment(\.colorScheme) private var scheme

    init(model: AppModel) { self.model = model }

    final class BannerWindow: UIWindow {
        var bannerBounds: CGRect = .zero
        override var canBecomeKey: Bool { false }
        override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
            bannerBounds.contains(point)
        }
    }

    final class Anchor: UIView {
        var banner: BannerWindow?
        var model: AppModel?
        var style: UIUserInterfaceStyle = .unspecified

        override func didMoveToWindow() {
            super.didMoveToWindow()
            install()
        }

        func install() {
            guard let scene = window?.windowScene, let model else {
                banner?.isHidden = true
                banner = nil
                return
            }
            if banner?.windowScene === scene {
                banner?.overrideUserInterfaceStyle = style
                return
            }
            banner?.isHidden = true
            let surface = BannerWindow(windowScene: scene)
            let layer = BannerLayer(model: model) { [weak surface] frame in
                surface?.bannerBounds = frame
            }
            let host = UIHostingController(rootView: layer)
            host.view.backgroundColor = .clear
            surface.backgroundColor = .clear
            surface.rootViewController = host
            surface.windowLevel = UIWindow.Level(rawValue: UIWindow.Level.normal.rawValue + 1)
            surface.overrideUserInterfaceStyle = style
            surface.isHidden = false
            banner = surface
        }
    }

    func makeUIView(context: Context) -> Anchor {
        let view = Anchor()
        view.isUserInteractionEnabled = false
        return view
    }

    func updateUIView(_ view: Anchor, context: Context) {
        view.model = model
        view.style = scheme == .dark ? .dark : .light
        view.install()
    }

    static func dismantleUIView(_ view: Anchor, coordinator: ()) {
        view.model = nil
        view.install()
    }
}

private struct BannerLayer: View {
    let model: AppModel
    let setBounds: (CGRect) -> Void

    var body: some View {
        ZStack(alignment: .top) {
            Color.clear.allowsHitTesting(false)
            if let toast = model.toast {
                ToastView(toast: toast)
                    .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }, action: setBounds)
                    .padding(.top, 6)
                    .transition(.slideIn(from: .top))
                    .onTapGesture { dismiss() }
                    .gesture(DragGesture(minimumDistance: 6).onEnded { v in
                        if v.translation.height < -8 || v.predictedEndTranslation.height < -40 { dismiss() }
                    })
            }
        }
        .onChange(of: model.toast == nil) { _, empty in
            if empty { setBounds(.zero) }
        }
    }

    private func dismiss() {
        withMotion(Motion.exit) { model.toast = nil }
    }
}
