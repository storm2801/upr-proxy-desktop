// Genera el icono maestro 1024×1024 para la app de macOS.
//
// Recorta el logo sobre un cuadrado de esquinas redondeadas con el margen que
// usan las apps de macOS, en vez de dejar un cuadrado blanco pegado al borde.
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
source.draw(in: content, from: .zero, operation: .sourceOver, fraction: 1.0)

NSGraphicsContext.restoreGraphicsState()

guard let data = bitmap.representation(using: .png, properties: [:]) else {
    exit(1)
}
try data.write(to: URL(fileURLWithPath: arguments[2]))
