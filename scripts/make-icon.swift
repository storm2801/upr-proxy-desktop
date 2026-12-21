// Genera el icono maestro 1024×1024 para la app de macOS.
//
// Fondo verde con degradado, esquinas redondeadas y el logo de la app en
// blanco, para que se lea bien en el Dock y en el Finder.
//
// Uso: swift make-icon.swift entrada.png salida.png

import AppKit

let arguments = CommandLine.arguments
guard arguments.count == 3 else {
    FileHandle.standardError.write("uso: swift make-icon.swift <entrada.png> <salida.png>\n".data(using: .utf8)!)
    exit(2)
}

guard let source = NSImage(contentsOfFile: arguments[1]) else {
    FileHandle.standardError.write("no se pudo leer \(arguments[1])\n".data(using: .utf8)!)
    exit(1)
}

let canvas = 1024
guard let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: canvas,
    pixelsHigh: canvas,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    exit(1)
}

/// Devuelve el logo pintado de blanco, conservando su transparencia.
func whiteLogo(from image: NSImage, size: NSSize) -> NSImage {
    let result = NSImage(size: size)
    result.lockFocus()
    let rect = NSRect(origin: .zero, size: size)
    image.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1.0)
    NSColor.white.setFill()
    rect.fill(using: .sourceIn)
    result.unlockFocus()
    return result
}

NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)

let full = NSRect(x: 0, y: 0, width: canvas, height: canvas)
NSColor.clear.setFill()
full.fill()

// Cuadrado interior con margen, como el resto de iconos del Dock.
let inset: CGFloat = 96
let content = full.insetBy(dx: inset, dy: inset)
let rounded = NSBezierPath(roundedRect: content, xRadius: 190, yRadius: 190)
rounded.addClip()

let gradient = NSGradient(
    starting: NSColor(srgbRed: 12.0 / 255.0, green: 124.0 / 255.0, blue: 52.0 / 255.0, alpha: 1.0),
    ending: NSColor(srgbRed: 20.0 / 255.0, green: 88.0 / 255.0, blue: 44.0 / 255.0, alpha: 1.0)
)
gradient?.draw(in: rounded, angle: -90)

let logoSize = NSSize(width: content.width, height: content.height)
let logo = whiteLogo(from: source, size: logoSize)
let logoRect = content.insetBy(dx: content.width * 0.13, dy: content.height * 0.13)
logo.draw(in: logoRect, from: .zero, operation: .sourceOver, fraction: 1.0)

NSGraphicsContext.restoreGraphicsState()

guard let data = bitmap.representation(using: .png, properties: [:]) else {
    exit(1)
}
try data.write(to: URL(fileURLWithPath: arguments[2]))
