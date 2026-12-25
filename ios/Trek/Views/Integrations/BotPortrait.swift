import SwiftUI
import UIKit

/// A character's picture as layers: the eyes over it, and the two moves of a big one. Its breath
/// and its wave are layer animations that the system runs by itself once they're added: no clock
/// in the app ticks for them, and no view is drawn again while they run.
struct BotPortrait: UIViewRepresentable {
    var picture: UIImage
    /// The eyes to draw over it now.
    var eyes: BotPicture?
    /// It breathes like this. Nil: it stands still.
    var breath: BotBreath?
    /// It has just come to need you: it waves, once.
    var waves = false
    /// Half of them breathe in while the other half breathe out.
    var turned = false

    func makeUIView(context: Context) -> BotPortraitView { BotPortraitView() }

    func updateUIView(_ view: BotPortraitView, context: Context) {
        view.show(picture, eyes: eyes)
        view.move(breath: breath, waves: waves, turned: turned)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: BotPortraitView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions()
    }
}

final class BotPortraitView: UIView {
    /// Leans as it waves; holds `figure`, which breathes. Both move from the feet.
    private let sway = CALayer()
    private let figure = CALayer()
    private let eyes = CALayer()
    private var eyesAt: CGRect?
    private var shown: (picture: UIImage, eyes: UIImage?)?
    private var breath: BotBreath?
    /// The breath that runs on `figure` now.
    private var breathing: BotBreath?
    private var turned = false
    private var waves = false
    private var waved = false

    private static let breathKey = "breath"
    private static let waveKey = "wave"

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        let feet = CGPoint(x: BotCast.feet.x, y: BotCast.feet.y)
        sway.anchorPoint = feet
        figure.anchorPoint = feet
        eyes.anchorPoint = .zero
        layer.addSublayer(sway)
        sway.addSublayer(figure)
        figure.addSublayer(eyes)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("made in code") }

    /// A layer of its own fades whatever is set on it: nothing here is meant to.
    private func atOnce(_ change: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        change()
        CATransaction.commit()
    }

    func show(_ picture: UIImage, eyes patch: BotPicture?) {
        atOnce {
            if shown?.picture !== picture { figure.contents = picture.cgImage }
            if shown?.eyes !== patch?.image { eyes.contents = patch?.image.cgImage }
            shown = (picture, patch?.image)
            if eyesAt != patch?.rect {
                eyesAt = patch?.rect
                place()
            }
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        atOnce(place)
    }

    private func place() {
        let side = CGRect(origin: .zero, size: bounds.size)
        let feet = CGPoint(x: side.width * BotCast.feet.x, y: side.height * BotCast.feet.y)
        sway.bounds = side
        sway.position = feet
        figure.bounds = side
        figure.position = feet
        if let at = eyesAt {
            eyes.bounds = CGRect(x: 0, y: 0, width: at.width * side.width, height: at.height * side.height)
            eyes.position = CGPoint(x: at.minX * side.width, y: at.minY * side.height)
        }
    }

    func move(breath: BotBreath?, waves: Bool, turned: Bool) {
        (self.breath, self.waves, self.turned) = (breath, waves, turned)
        moves()
    }

    /// The system takes a layer's animations away as it leaves the screen or the app leaves the
    /// front: they're added again as it comes back.
    override func didMoveToWindow() {
        super.didMoveToWindow()
        moves()
    }

    /// Makes what runs on the layers what's wanted.
    private func moves() {
        let onScreen = window != nil
        if let breath, onScreen {
            if breathing != breath || figure.animation(forKey: Self.breathKey) == nil {
                figure.add(breathes(breath), forKey: Self.breathKey)
                breathing = breath
            }
        } else {
            figure.removeAnimation(forKey: Self.breathKey)
            breathing = nil
        }
        if !waves {
            waved = false
            sway.removeAnimation(forKey: Self.waveKey)
        } else if onScreen, !waved {
            waved = true
            let wave = CAKeyframeAnimation(keyPath: "transform")
            wave.values = BotWave.leans.map { by -> NSValue in
                // Sideways by how far above the feet a point is: upright at the feet.
                var skew = CATransform3DIdentity
                skew.m21 = CGFloat(-by)
                return NSValue(caTransform3D: skew)
            }
            wave.duration = BotWave.seconds
            sway.add(wave, forKey: Self.waveKey)
        }
    }

    /// A breath out and in, over and over: taller and a little narrower, as a soft thing keeps
    /// its size. It begins where the character stands at rest, so it starts without a jump.
    private func breathes(_ breath: BotBreath) -> CAAnimation {
        let tall = CABasicAnimation(keyPath: "transform.scale.y")
        tall.fromValue = 1 - breath.depth
        tall.toValue = 1 + breath.depth
        let wide = CABasicAnimation(keyPath: "transform.scale.x")
        wide.fromValue = 1 / (1 - breath.depth).squareRoot()
        wide.toValue = 1 / (1 + breath.depth).squareRoot()
        let both = CAAnimationGroup()
        both.animations = [tall, wide]
        for part: CAAnimation in [tall, wide, both] { part.duration = breath.half }
        both.autoreverses = true
        both.repeatCount = .infinity
        both.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        // Half way through a breath it's as tall as at rest: begun there, on its way in or out.
        both.beginTime = figure.convertTime(CACurrentMediaTime(), from: nil) - breath.half * (turned ? 1.5 : 0.5)
        return both
    }
}
