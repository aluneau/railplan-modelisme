// Draws the application icon: swift tools/icon.swift <out.png> <pixels>
// A turnout on a night-blue baseboard, its branch ending on railplan's orange dot.
import AppKit

let out = CommandLine.arguments[1]
let px = Int(CommandLine.arguments[2])!
let space = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
// drawn on a 1024 grid, whatever the size
ctx.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)
func rgb(_ hex: Int, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: space, components: [CGFloat(hex >> 16 & 255) / 255, CGFloat(hex >> 8 & 255) / 255, CGFloat(hex & 255) / 255, a])!
}

let board = CGRect(x: 100, y: 100, width: 824, height: 824)
let shape = CGPath(roundedRect: board, cornerWidth: 186, cornerHeight: 186, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12 * CGFloat(px) / 1024), blur: 26 * CGFloat(px) / 1024, color: rgb(0x000000, 0.35))
ctx.addPath(shape)
ctx.setFillColor(rgb(0x1E4FB8))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shape)
ctx.clip()
let sky = CGGradient(colorsSpace: space, colors: [rgb(0x3B82F6), rgb(0x1B3FA0)] as CFArray, locations: [0, 1])!
ctx.drawLinearGradient(sky, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
// the dots of the plan, where they are big enough to be seen
if px >= 128 {
    ctx.setFillColor(rgb(0xFFFFFF, 0.16))
    for x in stride(from: 164, through: 860, by: 87) {
        for y in stride(from: 164, through: 860, by: 87) {
            ctx.fillEllipse(in: CGRect(x: x - 5, y: y - 5, width: 10, height: 10))
        }
    }
}

typealias Track = (Double) -> (CGPoint, CGPoint)  // 0...1 to point and direction
func bezier(_ p: [CGPoint]) -> Track {
    { t in
        let u = 1 - t
        let b = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]
        let d = [-3 * u * u, 3 * u * u - 6 * u * t, 6 * u * t - 3 * t * t, 3 * t * t]
        var q = CGPoint.zero, v = CGPoint.zero
        for i in 0..<4 {
            q.x += p[i].x * b[i]; q.y += p[i].y * b[i]
            v.x += p[i].x * d[i]; v.y += p[i].y * d[i]
        }
        let l = hypot(v.x, v.y)
        return (q, CGPoint(x: v.x / l, y: v.y / l))
    }
}
let main = bezier([CGPoint(x: 392, y: 60), CGPoint(x: 392, y: 360), CGPoint(x: 392, y: 660), CGPoint(x: 392, y: 970)])
let branch = bezier([CGPoint(x: 392, y: 230), CGPoint(x: 392, y: 470), CGPoint(x: 500, y: 640), CGPoint(x: 712, y: 712)])

func stroke(_ t: Track, off: CGFloat, width: CGFloat, color: CGColor) {
    ctx.beginPath()
    for i in 0...80 {
        let (p, d) = t(Double(i) / 80)
        let q = CGPoint(x: p.x - d.y * off, y: p.y + d.x * off)
        if i == 0 { ctx.move(to: q) } else { ctx.addLine(to: q) }
    }
    ctx.setLineWidth(width)
    ctx.setLineCap(.butt)
    ctx.setStrokeColor(color)
    ctx.strokePath()
}
func ties(_ t: Track, from: Double, count: Int) {
    ctx.setStrokeColor(rgb(0x6B4A32))
    ctx.setLineWidth(26)
    for i in 0..<count {
        let (p, d) = t(from + (1 - from) * (Double(i) + 0.5) / Double(count))
        ctx.move(to: CGPoint(x: p.x - d.y * 88, y: p.y + d.x * 88))
        ctx.addLine(to: CGPoint(x: p.x + d.y * 88, y: p.y - d.x * 88))
        ctx.strokePath()
    }
}
for t in [main, branch] { stroke(t, off: 0, width: 236, color: rgb(0x0F2A6B, 0.55)) }
for t in [main, branch] { stroke(t, off: 0, width: 212, color: rgb(0xE9E4DA)) }
ties(branch, from: 0.52, count: 5)
ties(main, from: 0, count: 15)
for t in [branch, main] {
    for side in [CGFloat(-54), 54] { stroke(t, off: side, width: 24, color: rgb(0x3A4250)) }
    for side in [CGFloat(-54), 54] { stroke(t, off: side, width: 9, color: rgb(0xAEB8C6)) }
}
// the free end, waiting for the next piece
let end = CGPoint(x: 712, y: 712)
func disc(_ r: CGFloat, _ c: CGColor) {
    ctx.setFillColor(c)
    ctx.fillEllipse(in: CGRect(x: end.x - r, y: end.y - r, width: 2 * r, height: 2 * r))
}
disc(136, rgb(0xFFFFFF))
disc(108, rgb(0xF97316))
ctx.restoreGState()

let rep = NSBitmapImageRep(cgImage: ctx.makeImage()!)
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
