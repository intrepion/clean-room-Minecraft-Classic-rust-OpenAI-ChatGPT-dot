import SwiftUI
import MetalKit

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
            let renderer = try TerrainRenderer(view: surface, device: device, seed: 20261219)
            self.renderer = renderer
            surface.delegate = renderer
            view = surface
            surface.setNeedsDisplay()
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
private final class TerrainRenderer: NSObject, MTKViewDelegate {
    private enum SetupError: Error { case commandQueue, shader, depth, terrain }

    private let queue: any MTLCommandQueue
    private let pipeline: any MTLRenderPipelineState
    private let depth: any MTLDepthStencilState
    private let vertices: any MTLBuffer
    private let vertexCount: Int
    private let camera: IslandSession.Camera

    init(view: MTKView, device: any MTLDevice, seed: UInt32) throws {
        let world = try IslandSession(seed: seed)
        let mesh = world.terrainVertices()
        guard let buffer = mesh.withUnsafeBytes({ bytes in
            bytes.baseAddress.flatMap { device.makeBuffer(bytes: $0, length: bytes.count) }
        }) else { throw SetupError.terrain }
        self.vertices = buffer
        self.vertexCount = mesh.count / 6
        self.camera = world.camera()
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
