import Foundation
import ScreenCaptureKit
import CoreMedia
import AVFoundation

// MARK: - CLI Argument Parsing

struct Config {
    var appName: String? = nil
    var captureAll: Bool = false
    var sampleRate: Int = 16000
}

func parseArgs() -> Config {
    var config = Config()
    let args = CommandLine.arguments
    var i = 1
    while i < args.count {
        switch args[i] {
        case "--app-name":
            i += 1
            if i < args.count { config.appName = args[i] }
        case "--all":
            config.captureAll = true
        case "--sample-rate":
            i += 1
            if i < args.count { config.sampleRate = Int(args[i]) ?? 16000 }
        case "--help":
            fputs("Usage: scribe-audio-tap [--app-name <name>] [--all] [--sample-rate <hz>]\n", stderr)
            fputs("  --app-name <name>   Capture audio from a specific app (e.g., \"zoom.us\")\n", stderr)
            fputs("  --all               Capture all system audio\n", stderr)
            fputs("  --sample-rate <hz>  Output sample rate (default: 16000)\n", stderr)
            exit(0)
        default:
            fputs("Unknown argument: \(args[i])\n", stderr)
            exit(1)
        }
        i += 1
    }
    if config.appName == nil && !config.captureAll {
        config.captureAll = true
    }
    return config
}

// MARK: - Audio Capture Delegate

class AudioCaptureDelegate: NSObject, SCStreamDelegate, SCStreamOutput {
    let outputHandle: FileHandle

    init(outputHandle: FileHandle) {
        self.outputHandle = outputHandle
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sampleBuffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio else { return }

        guard let blockBuffer = CMSampleBufferGetDataBuffer(sampleBuffer) else {
            return
        }

        var length = 0
        var dataPointer: UnsafeMutablePointer<Int8>?
        let status = CMBlockBufferGetDataPointer(blockBuffer, atOffset: 0, lengthAtOffsetOut: nil, totalLengthOut: &length, dataPointerOut: &dataPointer)

        guard status == kCMBlockBufferNoErr, let ptr = dataPointer else {
            return
        }

        let data = Data(bytes: ptr, count: length)
        outputHandle.write(data)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        fputs("Stream stopped with error: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
}

// MARK: - Main

let config = parseArgs()

// Handle SIGTERM/SIGPIPE gracefully
signal(SIGTERM) { _ in exit(0) }
signal(SIGPIPE) { _ in exit(0) }

let semaphore = DispatchSemaphore(value: 0)

Task {
    do {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)

        var filter: SCContentFilter

        if let appName = config.appName {
            guard let app = content.applications.first(where: {
                $0.bundleIdentifier.localizedCaseInsensitiveContains(appName) ||
                $0.applicationName.localizedCaseInsensitiveContains(appName)
            }) else {
                fputs("Error: Could not find application matching '\(appName)'\n", stderr)
                fputs("Running applications:\n", stderr)
                for app in content.applications {
                    fputs("  \(app.applicationName) (\(app.bundleIdentifier))\n", stderr)
                }
                exit(1)
            }
            fputs("Capturing audio from: \(app.applicationName) (\(app.bundleIdentifier))\n", stderr)
            filter = SCContentFilter(desktopIndependentWindow: content.windows.first!)
            // For app-specific capture, use an excluding filter with all other apps excluded
            let excludedApps = content.applications.filter { $0.bundleIdentifier != app.bundleIdentifier }
            filter = SCContentFilter(display: content.displays.first!, excludingApplications: excludedApps, exceptingWindows: [])
        } else {
            // Capture all system audio
            fputs("Capturing all system audio\n", stderr)
            filter = SCContentFilter(display: content.displays.first!, excludingApplications: [], exceptingWindows: [])
        }

        let streamConfig = SCStreamConfiguration()
        streamConfig.capturesAudio = true
        streamConfig.excludesCurrentProcessAudio = true
        streamConfig.channelCount = 1
        streamConfig.sampleRate = config.sampleRate

        // Disable video capture
        streamConfig.width = 2
        streamConfig.height = 2
        streamConfig.minimumFrameInterval = CMTime(value: 1, timescale: 1) // 1 fps minimum

        let stream = SCStream(filter: filter, configuration: streamConfig, delegate: nil)

        let delegate = AudioCaptureDelegate(outputHandle: FileHandle.standardOutput)

        try stream.addStreamOutput(delegate, type: .audio, sampleHandlerQueue: DispatchQueue(label: "audio-queue"))

        try await stream.startCapture()

        fputs("Audio capture started (sample rate: \(config.sampleRate)Hz, mono, f32le)\n", stderr)

        // Wait until terminated
        semaphore.wait()

    } catch {
        fputs("Error: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
}

// Keep the main thread alive
RunLoop.main.run()
