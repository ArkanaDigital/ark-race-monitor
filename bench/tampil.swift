// Kapan setiap gambar bernomor benar-benar ditampilkan penyusun layar macOS. Yang direkam hanya satu jendela milik
// proses yang diberikan, dan yang disimpan hanya terang 20 petak penanda di gambar uji, bukan gambarnya.
//   tampil PID DETIK "x0 y lebar_petak" ...     (titik, satu per sumber)
// Keluaran: waktu_tampil sumber terang x 20. Jamnya sama dengan jam aplikasi (CLOCK_MONOTONIC_RAW).
import CoreMedia
import Foundation
import ScreenCaptureKit

struct Row { let x: Double, y: Double, cell: Double }
let args = CommandLine.arguments
guard args.count > 3, let pid = Int32(args[1]), let seconds = Double(args[2]) else { exit(2) }
let rows = args[3...].map { s -> Row in
    let v = s.split(separator: " ").compactMap { Double($0) }
    return Row(x: v[0], y: v[1], cell: v[2])
}
var base = mach_timebase_info_data_t()
mach_timebase_info(&base)
let tick = Double(base.numer) / Double(base.denom) / 1e9
let ahead = Double(clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW)) / 1e9 - Double(mach_absolute_time()) * tick

final class Reader: NSObject, SCStreamOutput {
    var out = ""
    func stream(_ s: SCStream, didOutputSampleBuffer b: CMSampleBuffer, of type: SCStreamOutputType) {
        guard let all = CMSampleBufferGetSampleAttachmentsArray(b, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let info = all.first, let raw = info[.status] as? Int, raw == SCFrameStatus.complete.rawValue,
              let shown = info[.displayTime] as? UInt64, let px = b.imageBuffer else { return }
        CVPixelBufferLockBaseAddress(px, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(px, .readOnly) }
        let step = CVPixelBufferGetBytesPerRow(px)
        let p = CVPixelBufferGetBaseAddress(px)!.assumingMemoryBound(to: UInt8.self)
        for (i, r) in rows.enumerated() {
            out += String(format: "%.6f %d", Double(shown) * tick + ahead, i)
            for k in 0..<20 {
                var sum = 0
                let cx = Int(r.x + (Double(k) + 0.5) * r.cell), cy = Int(r.y)
                for y in cy - 5..<cy + 5 { for x in cx - 5..<cx + 5 { sum += Int(p[y * step + x * 4 + 1]) } }
                out += " \(sum / 100)"
            }
            out += "\n"
        }
    }
}

_ = CGMainDisplayID()  // tanpa ini ScreenCaptureKit berhenti karena belum terhubung ke penyusun layar
let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
guard let window = content.windows.filter({ $0.owningApplication?.processID == pid })
    .max(by: { $0.frame.width < $1.frame.width }) else { print("jendela tidak ditemukan"); exit(3) }
let set = SCStreamConfiguration()
set.width = Int(window.frame.width)
set.height = Int(window.frame.height)
set.minimumFrameInterval = CMTime(value: 1, timescale: 240)
set.queueDepth = 8
set.showsCursor = false
set.pixelFormat = kCVPixelFormatType_32BGRA
let reader = Reader()
let stream = SCStream(filter: SCContentFilter(desktopIndependentWindow: window), configuration: set, delegate: nil)
let queue = DispatchQueue(label: "baca")
try stream.addStreamOutput(reader, type: .screen, sampleHandlerQueue: queue)
stream.startCapture { if let error = $0 { fputs("\(error.localizedDescription)\n", stderr); exit(4) } }
try await Task.sleep(for: .seconds(seconds), tolerance: .zero)
// Tanpa stopCapture: panggilan itu tidak pernah kembali kalau jendelanya sudah ditutup. Rekaman berakhir bersama proses ini.
queue.sync { print(reader.out, terminator: "") }
