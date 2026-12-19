import SwiftUI
import MetalKit
import QuartzCore

@main
struct OchreReachApp: App {
    var body: some Scene {
        WindowGroup {
            TerrainView()
                .ignoresSafeArea()
        }
    }
}

private struct TerrainView: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> TerrainController { TerrainController() }
    func updateUIViewController(_ controller: TerrainController, context: Context) {}
}

private final class TerrainController: UIViewController {
    private var renderer: TerrainRenderer?
    private var storage: IslandStorage?
    private var storageNotice: UILabel?
    private var input = TouchNavigation()
    private var clock = IslandClock()
    private var displayLink: CADisplayLink?

    override func viewDidLoad() {
        super.viewDidLoad()
        NotificationCenter.default.addObserver(
            self, selector: #selector(stopNavigation),
            name: UIApplication.willResignActiveNotification, object: nil
        )
        NotificationCenter.default.addObserver(
            self, selector: #selector(didEnterBackground),
            name: UIApplication.didEnterBackgroundNotification, object: nil
        )
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        stopNavigation()
    }

    @objc private func stopNavigation() {
        input = TouchNavigation()
        stopClock()
    }

    private func stopClock() {
        displayLink?.invalidate()
        displayLink = nil
        clock.reset()
    }

    private func startClock() {
        guard displayLink == nil else { return }
        let target = NavigationFrame { [weak self] link in
            guard let self else { link.invalidate(); return }
            self.advanceNavigation(link)
        }
        let link = CADisplayLink(target: target, selector: #selector(NavigationFrame.frame(_:)))
        link.preferredFramesPerSecond = 60
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    private func advanceNavigation(_ link: CADisplayLink) {
        guard let world = storage?.session, let surface = view as? MTKView else {
            stopClock()
            return
        }
        let ticks = clock.ticks(at: link.timestamp)
        guard ticks != 0 else { return }
        let before = world.camera().position
        for _ in 0..<ticks { input.tick(world) }
        if world.camera().position != before {
            surface.setNeedsDisplay()
        } else if !input.isWalking {
            stopClock()
        }
    }

    @objc private func walk(_ gesture: UIPanGestureRecognizer) {
        switch gesture.state {
        case .began, .changed:
            let delta = gesture.translation(in: gesture.view)
            input.walk(x: Double(delta.x), y: Double(delta.y))
            if input.isWalking { startClock() }
        default:
            input.stopWalking()
        }
    }

    @objc private func look(_ gesture: UIPanGestureRecognizer) {
        switch gesture.state {
        case .began, .changed, .ended:
            let delta = gesture.translation(in: gesture.view)
            if let world = storage?.session,
               input.look(world, x: Double(delta.x), y: Double(delta.y)) {
                view.setNeedsDisplay()
            }
            if gesture.state == .ended { input.stopLooking() }
        default:
            input.stopLooking()
        }
    }

    private func installNavigation(on surface: MTKView) {
        let lookArea = UIView()
        let walkArea = UILabel()
        walkArea.text = "Drag to walk"
        walkArea.textAlignment = .center
        walkArea.textColor = .white
        walkArea.font = .preferredFont(forTextStyle: .footnote)
        walkArea.backgroundColor = UIColor.black.withAlphaComponent(0.65)
        walkArea.layer.cornerRadius = 14
        walkArea.clipsToBounds = true
        walkArea.isUserInteractionEnabled = true

        let walkPan = UIPanGestureRecognizer(target: self, action: #selector(walk(_:)))
        let lookPan = UIPanGestureRecognizer(target: self, action: #selector(look(_:)))
        walkPan.maximumNumberOfTouches = 1
        lookPan.maximumNumberOfTouches = 1
        walkArea.addGestureRecognizer(walkPan)
        lookArea.addGestureRecognizer(lookPan)
        for area in [walkArea as UIView, lookArea] {
            area.translatesAutoresizingMaskIntoConstraints = false
            surface.addSubview(area)
        }
        let safe = surface.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            walkArea.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 12),
            walkArea.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -12),
            walkArea.widthAnchor.constraint(equalToConstant: 116),
            walkArea.heightAnchor.constraint(equalToConstant: 92),
            lookArea.leadingAnchor.constraint(equalTo: safe.centerXAnchor),
            lookArea.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            lookArea.topAnchor.constraint(equalTo: safe.topAnchor),
            lookArea.bottomAnchor.constraint(equalTo: safe.bottomAnchor)
        ])
    }

    @objc private func didEnterBackground() {
        do {
            try storage?.save()
        } catch {
            showStorageNotice("Could not save the island.")
        }
    }

    private func showStorageNotice(_ text: String) {
        if let notice = storageNotice {
            notice.text = text
            return
        }
        let notice = UILabel()
        notice.text = text
        notice.textColor = .white
        notice.backgroundColor = UIColor.black.withAlphaComponent(0.75)
        notice.font = .preferredFont(forTextStyle: .footnote)
        notice.numberOfLines = 0
        notice.textAlignment = .center
        notice.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(notice)
        NSLayoutConstraint.activate([
            notice.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            notice.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            notice.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor)
        ])
        storageNotice = notice
    }

    override func loadView() {
        guard let device = MTLCreateSystemDefaultDevice() else {
            showFailure("Metal is not available on this device.")
            return
        }
        let surface = MTKView(frame: .zero, device: device)
        surface.colorPixelFormat = .bgra8Unorm
        surface.depthStencilPixelFormat = .depth32Float
        surface.clearColor = MTLClearColor(red: 0.52, green: 0.72, blue: 0.73, alpha: 1)
        surface.clearDepth = 1
        surface.isPaused = true
        surface.enableSetNeedsDisplay = true
        do {
            guard let support = FileManager.default.urls(
                for: .applicationSupportDirectory, in: .userDomainMask
            ).first else {
                showFailure("Could not locate local island storage.")
                return
            }
            let path = support.appendingPathComponent("Ochre Reach", isDirectory: true)
                .appendingPathComponent("island.save")
            let storage = try IslandStorage.open(at: path, seed: 20261219)
            let renderer = try TerrainRenderer(view: surface, device: device, world: storage.session)
            self.storage = storage
            self.renderer = renderer
            surface.delegate = renderer
            view = surface
            installNavigation(on: surface)
            surface.setNeedsDisplay()
            if !storage.canSave {
                showStorageNotice("Existing save could not be opened. It won’t be overwritten.")
            }
        } catch {
            showFailure("The island could not be drawn: \(error)")
        }
    }

    private func showFailure(_ text: String) {
        let message = UILabel()
        message.backgroundColor = .systemBackground
        message.textAlignment = .center
        message.numberOfLines = 0
        message.text = text
        view = message
    }
}

@MainActor
private final class NavigationFrame: NSObject {
    private let step: (CADisplayLink) -> Void

    init(_ step: @escaping (CADisplayLink) -> Void) { self.step = step }

    @objc func frame(_ link: CADisplayLink) { step(link) }
}

@MainActor
private final class TerrainRenderer: NSObject, MTKViewDelegate {
    private enum SetupError: Error { case commandQueue, shader, depth, terrain }

    private let queue: any MTLCommandQueue
    private let pipeline: any MTLRenderPipelineState
    private let depth: any MTLDepthStencilState
    private let vertices: any MTLBuffer
    private let vertexCount: Int
    private let world: IslandSession

    init(view: MTKView, device: any MTLDevice, world: IslandSession) throws {
        let mesh = world.terrainVertices()
        guard let buffer = mesh.withUnsafeBytes({ bytes in
            bytes.baseAddress.flatMap { device.makeBuffer(bytes: $0, length: bytes.count) }
        }) else { throw SetupError.terrain }
        self.vertices = buffer
        self.vertexCount = mesh.count / 6
        self.world = world
        guard let queue = device.makeCommandQueue() else { throw SetupError.commandQueue }
        self.queue = queue
        let shaderURL = Bundle.main.url(forResource: "Island", withExtension: "metal")
        guard let shaderURL else { throw SetupError.shader }
        let library = try device.makeLibrary(
            source: String(contentsOf: shaderURL, encoding: .utf8), options: nil
        )
        let config = MTLRenderPipelineDescriptor()
        guard let vertex = library.makeFunction(name: "island_vertex"),
              let fragment = library.makeFunction(name: "island_fragment") else {
            throw SetupError.shader
        }
        config.vertexFunction = vertex
        config.fragmentFunction = fragment
        config.colorAttachments[0].pixelFormat = view.colorPixelFormat
        config.depthAttachmentPixelFormat = view.depthStencilPixelFormat
        self.pipeline = try device.makeRenderPipelineState(descriptor: config)
        let depth = MTLDepthStencilDescriptor()
        depth.depthCompareFunction = .less
        depth.isDepthWriteEnabled = true
        guard let depthState = device.makeDepthStencilState(descriptor: depth) else {
            throw SetupError.depth
        }
        self.depth = depthState
        super.init()
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
        view.setNeedsDisplay()
    }

    func draw(in view: MTKView) {
        let size = view.drawableSize
        guard size.width > 0, size.height > 0,
              let pass = view.currentRenderPassDescriptor, let drawable = view.currentDrawable,
              let commands = queue.makeCommandBuffer(),
              let encoder = commands.makeRenderCommandEncoder(descriptor: pass) else { return }
        let camera = world.camera()
        var uniforms = (
            SIMD4(camera.position.x, camera.position.y, camera.position.z, Float(size.height / size.width)),
            SIMD4(camera.direction.x, camera.direction.y, camera.direction.z, 0)
        )
        encoder.setRenderPipelineState(pipeline)
        encoder.setDepthStencilState(depth)
        encoder.setVertexBuffer(vertices, offset: 0, index: 0)
        encoder.setVertexBytes(&uniforms, length: MemoryLayout.size(ofValue: uniforms), index: 1)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: vertexCount)
        encoder.endEncoding()
        commands.present(drawable)
        commands.commit()
    }
}
