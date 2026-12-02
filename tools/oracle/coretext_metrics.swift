// CoreText's line metrics of a font file (milestone 2.6, criterion 3).
//
// Usage: swift tools/oracle/coretext_metrics.swift FONT.ttf
//
// Prints one JSON object: ascent, descent and leading as CoreText reports
// them for the font at a size equal to its units per em (so the values are
// in font units), and units_per_em. Exits 1 if the file has no font, 2 on a
// usage error. macOS only.

import CoreText
import Foundation

func fail(_ message: String, _ code: Int32) -> Never {
    FileHandle.standardError.write(Data("coretext_metrics: \(message)\n".utf8))
    exit(code)
}

let arguments = CommandLine.arguments
guard arguments.count == 2 else {
    fail("usage: coretext_metrics.swift FONT", 2)
}
let url = URL(fileURLWithPath: arguments[1]) as CFURL
guard
    let descriptors = CTFontManagerCreateFontDescriptorsFromURL(url) as? [CTFontDescriptor],
    let descriptor = descriptors.first
else {
    fail("no font in \(arguments[1])", 1)
}
let probe = CTFontCreateWithFontDescriptor(descriptor, 12, nil)
let unitsPerEm = Double(CTFontGetUnitsPerEm(probe))
let font = CTFontCreateWithFontDescriptor(descriptor, CGFloat(unitsPerEm), nil)
let metrics: [String: Double] = [
    "ascent": Double(CTFontGetAscent(font)),
    "descent": Double(CTFontGetDescent(font)),
    "leading": Double(CTFontGetLeading(font)),
    "units_per_em": unitsPerEm,
]
guard
    let data = try? JSONSerialization.data(withJSONObject: metrics, options: [.sortedKeys]),
    let text = String(data: data, encoding: .utf8)
else {
    fail("cannot encode the metrics", 1)
}
print(text)
