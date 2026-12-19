import CoreGraphics
import Foundation
import ImageIO

enum PixelFailure: Error { case unreadableImage, couldNotSample }

@main
enum TerrainPixels {
    static func main() throws {
        let url = URL(fileURLWithPath: CommandLine.arguments[1])
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { throw PixelFailure.unreadableImage }
        let size = 96
        var rgba = [UInt8](repeating: 0, count: size * size * 4)
        let sampled = rgba.withUnsafeMutableBytes { bytes -> Bool in
            guard let space = CGColorSpace(name: CGColorSpace.sRGB),
                  let context = CGContext(
                      data: bytes.baseAddress, width: size, height: size, bitsPerComponent: 8,
                      bytesPerRow: size * 4, space: space,
                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                          | CGBitmapInfo.byteOrder32Big.rawValue
                  ) else { return false }
            context.interpolationQuality = .none
            context.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
            return true
        }
        guard sampled else { throw PixelFailure.couldNotSample }

        var sky = 0
        var terrain = 0
        // Ignore status, home indicator and frame edges; color criteria are coarse
        // so the test is not tied to an exact simulator size or antialiasing.
        let region = 12..<(size - 12)
        for y in region {
            for x in region {
                let offset = (y * size + x) * 4
                let (r, g, b) = (Int(rgba[offset]), Int(rgba[offset + 1]), Int(rgba[offset + 2]))
                if g > r + 22 && b > r + 22 && abs(g - b) < 25 && g > 120 { sky += 1 }
                if r > g + 25 && g > b + 12 && r > 75 { terrain += 1 }
            }
        }
        let total = region.count * region.count
        print("Metal frame: \(terrain)/\(total) ochre terrain samples, \(sky)/\(total) teal sky samples")
        // A plain clear or a diagnostic label cannot pass.
        if terrain < total / 25 || sky < total / 25 { exit(1) }
    }
}
