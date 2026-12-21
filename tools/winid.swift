import CoreGraphics
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
var best = (0, 0.0)
for w in list where (w[kCGWindowOwnerName as String] as? String) == "railplan" {
  let n = w[kCGWindowNumber as String] as! Int
  let b = w[kCGWindowBounds as String] as! [String: Double]
  let area = (b["Width"] ?? 0) * (b["Height"] ?? 0)
  if area > best.1 { best = (n, area) }
}
print(best.0)
