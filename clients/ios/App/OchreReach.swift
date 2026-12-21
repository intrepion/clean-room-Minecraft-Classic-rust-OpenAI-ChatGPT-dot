import SwiftUI
import MetalKit
import QuartzCore
import UniformTypeIdentifiers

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

private final class TerrainController: UIViewController, UIDocumentPickerDelegate {
    private var renderer: TerrainRenderer?
    private var storage: IslandStorage?
    private var backupExport: IslandBackup?
    private weak var restorePicker: UIDocumentPickerViewController?
    private var restoreInProgress = false
    private var storageNotice: UILabel?
    private var input = TouchNavigation()
    private var clock = IslandClock()
    private var displayLink: CADisplayLink?
    private weak var aimRing: UIView?
    private weak var breakButton: UIButton?
    private var material: IslandSession.Material = .ochre

    override func viewDidLoad() {
        super.viewDidLoad()
        NotificationCenter.default.addObserver(
            self, selector: #selector(resumeNavigation),
            name: UIApplication.didBecomeActiveNotification, object: nil
        )
        NotificationCenter.default.addObserver(
            self, selector: #selector(stopNavigation),
            name: UIApplication.willResignActiveNotification, object: nil
        )
        NotificationCenter.default.addObserver(
            self, selector: #selector(didEnterBackground),
            name: UIApplication.didEnterBackgroundNotification, object: nil
        )
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        resumeNavigation()
    }

    @objc private func resumeNavigation() {
        if viewIfLoaded?.window != nil, storage != nil, backupExport == nil, !restoreInProgress,
           UIApplication.shared.applicationState == .active { startClock() }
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
            updateAim(world)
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
                updateAim(world)
                view.setNeedsDisplay()
            }
            if gesture.state == .ended { input.stopLooking() }
        default:
            input.stopLooking()
        }
    }

    @objc private func jump() {
        input.requestJump()
        startClock()
    }

    @objc private func breakBlock() { edit(.breakBlock) }
    @objc private func placeBlock() { edit(material.edit) }

    @objc private func cycleMaterial(_ button: UIButton) {
        material = material.next
        showMaterial(on: button)
    }

    private func showMaterial(on button: UIButton) {
        button.configuration?.title = material.title
        button.accessibilityValue = material.title
    }

    private func edit(_ action: IslandSession.Edit) {
        guard let world = storage?.session, let renderer, world.edit(action) else { return }
        if !renderer.reloadTerrain() {
            showFailure("Terrain could not be redrawn.")
            stopNavigation()
            return
        }
        updateAim(world)
        view.setNeedsDisplay()
        startClock()
    }

    private func updateAim(_ world: IslandSession) {
        let target = world.hasBreakTarget
        if aimRing?.isHidden == target { aimRing?.isHidden = !target }
        let value = target ? "Block in reach" : "No breakable block in reach"
        if breakButton?.accessibilityValue != value {
            breakButton?.accessibilityValue = value
        }
    }

    @objc private func exportBackup() {
        guard presentedViewController == nil, backupExport == nil,
              !restoreInProgress, let storage else { return }
        do {
            let backup = try storage.stageBackup(in: FileManager.default.temporaryDirectory)
            let picker = UIDocumentPickerViewController(forExporting: [backup.url], asCopy: true)
            picker.delegate = self
            picker.modalPresentationStyle = .fullScreen
            stopNavigation()
            backupExport = backup
            present(picker, animated: true)
        } catch {
            showStorageNotice("Could not prepare a world backup.")
        }
    }

    @objc private func chooseBackup() {
        guard presentedViewController == nil, backupExport == nil,
              !restoreInProgress, let storage else { return }
        guard storage.canSave else {
            showStorageNotice("Restore is unavailable while the existing save is unreadable.")
            return
        }
        #if OCHRE_IOS_RESTORE_PROBE && targetEnvironment(simulator)
        if ProcessInfo.processInfo.arguments.contains("--restore-confirmation-fixture") {
            // The probe uses only a known file seeded inside its disposable app.
            // The standard simulator and device builds do not include this path.
            let support = FileManager.default.urls(
                for: .applicationSupportDirectory, in: .userDomainMask
            ).first
            let copy = support?.appendingPathComponent("Ochre Reach", isDirectory: true)
                .appendingPathComponent("ochre-restore-fixture.ocr")
            let candidate = copy.flatMap { try? IslandStorage.readBackupCopy(at: $0) }
            restoreInProgress = true
            stopNavigation()
            confirmBackup(candidate)
            return
        }
        #endif
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.delegate = self
        picker.allowsMultipleSelection = false
        picker.modalPresentationStyle = .fullScreen
        restorePicker = picker
        restoreInProgress = true
        stopNavigation()
        present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard controller === restorePicker else {
            finishBackupExport()
            return
        }
        // Read only the picker-owned copy. Hold the validated session, not a URL,
        // through confirmation so a changed provider file cannot switch the world.
        let candidate = urls.count == 1 ? urls.first.flatMap {
            try? IslandStorage.readBackupCopy(at: $0)
        } : nil
        restorePicker = nil
        if controller.isBeingDismissed,
           let transition = controller.transitionCoordinator,
           transition.animate(alongsideTransition: nil, completion: { [weak self] _ in
               self?.confirmBackup(candidate)
           }) {
            return
        }
        if controller.presentingViewController != nil {
            controller.dismiss(animated: true) { [weak self] in
                self?.confirmBackup(candidate)
            }
        } else {
            confirmBackup(candidate)
        }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        if controller === restorePicker {
            restorePicker = nil
            finishBackupRestore()
        } else {
            finishBackupExport()
        }
    }

    private func confirmBackup(_ candidate: IslandSession?) {
        guard let candidate else {
            showStorageNotice("That file is not a valid Ochre Reach backup.")
            finishBackupRestore()
            return
        }
        guard viewIfLoaded?.window != nil, presentedViewController == nil else {
            finishBackupRestore()
            return
        }
        let alert = UIAlertController(
            title: "Replace this island?",
            message: "This replaces your current island, including unsaved edits. Cancel and tap Backup first if you want to keep it.",
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { [weak self] _ in
            self?.finishBackupRestore()
        })
        alert.addAction(UIAlertAction(title: "Replace island", style: .destructive) { [weak self] _ in
            self?.replaceIsland(with: candidate)
        })
        present(alert, animated: true)
    }

    private func replaceIsland(with candidate: IslandSession) {
        defer { finishBackupRestore() }
        guard let current = storage, let surface = view as? MTKView, let device = surface.device else {
            return
        }
        do {
            // Prepare the new view first; neither renderer nor session changes
            // until the normal save is replaced atomically.
            let replacementRenderer = try TerrainRenderer(view: surface, device: device, world: candidate)
            guard let replacement = try current.restoreConfirmed(candidate) else {
                showStorageNotice("The existing save was preserved. Restore was not performed.")
                return
            }
            storage = replacement
            renderer = replacementRenderer
            surface.delegate = replacementRenderer
            updateAim(candidate)
            surface.setNeedsDisplay()
            showStorageNotice("Island restored.")
        } catch {
            showStorageNotice("Could not restore the backup. The current island was kept.")
        }
    }

    private func finishBackupRestore() {
        restoreInProgress = false
        resumeNavigation()
    }

    private func finishBackupExport() {
        backupExport = nil
        resumeNavigation()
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
        func actionButton(_ title: String, _ id: String, _ action: Selector) -> UIButton {
            var configuration = UIButton.Configuration.filled()
            configuration.title = title
            configuration.baseBackgroundColor = UIColor.black.withAlphaComponent(0.65)
            configuration.baseForegroundColor = .white
            let button = UIButton(configuration: configuration)
            button.accessibilityIdentifier = id
            button.addTarget(self, action: action, for: .touchUpInside)
            button.widthAnchor.constraint(greaterThanOrEqualToConstant: 88).isActive = true
            button.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
            return button
        }

        let breakButton = actionButton("Break", "break-block", #selector(breakBlock))
        self.breakButton = breakButton
        let materialButton = actionButton(material.title, "select-material", #selector(cycleMaterial(_:)))
        materialButton.accessibilityLabel = "Building material"
        materialButton.accessibilityHint = "Cycles to the next block material"
        showMaterial(on: materialButton)
        let files = UIStackView(arrangedSubviews: [
            actionButton("Backup", "export-backup", #selector(exportBackup)),
            actionButton("Restore", "restore-backup", #selector(chooseBackup)),
        ])
        files.spacing = 6
        let actions = UIStackView(arrangedSubviews: [
            actionButton("Jump", "jump", #selector(jump)),
            breakButton,
            actionButton("Place", "place-block", #selector(placeBlock)),
            materialButton,
            files,
        ])
        actions.axis = .vertical
        actions.alignment = .trailing
        actions.spacing = 6
        actions.translatesAutoresizingMaskIntoConstraints = false
        surface.addSubview(actions)

        let ring = UIView()
        let ringSize: CGFloat = 26
        ring.isUserInteractionEnabled = false
        ring.isAccessibilityElement = false
        ring.isHidden = true
        ring.translatesAutoresizingMaskIntoConstraints = false
        ring.layer.cornerRadius = ringSize / 2
        ring.layer.borderWidth = 2
        ring.layer.borderColor = UIColor(red: 1, green: 0.82, blue: 0.50, alpha: 1).cgColor
        ring.layer.shadowColor = UIColor.black.cgColor
        ring.layer.shadowOpacity = 0.9
        ring.layer.shadowOffset = .zero
        ring.layer.shadowRadius = 2
        ring.layer.shadowPath = UIBezierPath(
            ovalIn: CGRect(x: 0, y: 0, width: ringSize, height: ringSize)
        ).cgPath
        surface.addSubview(ring)
        aimRing = ring
        let aim = UILabel()
        aim.text = "+"
        aim.font = .monospacedSystemFont(ofSize: 19, weight: .medium)
        aim.textColor = .white
        aim.shadowColor = .black
        aim.shadowOffset = CGSize(width: 1, height: 1)
        aim.isAccessibilityElement = false
        aim.translatesAutoresizingMaskIntoConstraints = false
        surface.addSubview(aim)

        let safe = surface.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            ring.centerXAnchor.constraint(equalTo: surface.centerXAnchor),
            ring.centerYAnchor.constraint(equalTo: surface.centerYAnchor),
            ring.widthAnchor.constraint(equalToConstant: ringSize),
            ring.heightAnchor.constraint(equalToConstant: ringSize),
            aim.centerXAnchor.constraint(equalTo: surface.centerXAnchor),
            aim.centerYAnchor.constraint(equalTo: surface.centerYAnchor),
            actions.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -12),
            actions.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -12),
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
            updateAim(storage.session)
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
    private var terrain: (buffer: any MTLBuffer, count: Int)
    private let device: any MTLDevice
    private let world: IslandSession

    init(view: MTKView, device: any MTLDevice, world: IslandSession) throws {
        guard let terrain = Self.makeTerrain(device: device, world: world) else {
            throw SetupError.terrain
        }
        self.terrain = terrain
        self.device = device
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

    private static func makeTerrain(device: any MTLDevice, world: IslandSession)
        -> (buffer: any MTLBuffer, count: Int)? {
        world.withTerrainVertices { mesh in
            let bytes = UnsafeRawBufferPointer(mesh)
            guard let base = bytes.baseAddress, !bytes.isEmpty,
                  let buffer = device.makeBuffer(bytes: base, length: bytes.count) else { return nil }
            return (buffer, mesh.count / 6)
        }
    }

    func reloadTerrain() -> Bool {
        guard let replacement = Self.makeTerrain(device: device, world: world) else { return false }
        // Already submitted command buffers retain the previous buffer.
        terrain = replacement
        return true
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
        encoder.setVertexBuffer(terrain.buffer, offset: 0, index: 0)
        encoder.setVertexBytes(&uniforms, length: MemoryLayout.size(ofValue: uniforms), index: 1)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: terrain.count)
        encoder.endEncoding()
        commands.present(drawable)
        commands.commit()
    }
}
