// swift-tools-version: 6.2

import PackageDescription

let simulator = Context.environment["ACORN_PLATFORM"] == "simulator"
let rustLib = Context.packageDirectory + "/rust/target/" + (simulator ? "aarch64-apple-ios-sim" : "aarch64-apple-ios") + "/release"

let package = Package(
    name: "Matinee",
    platforms: [
        .iOS("26.1"),
        .macOS(.v15),
    ],
    products: [
        // Standalone installable iOS app (selected by xtool.yml `product: Matinee`).
        .library(name: "Matinee", targets: ["MatineeApp"]),
        // Hosted UI library imported by Acorn.
        .library(name: "MatineeUI", targets: ["MatineeUI"]),
    ],
    dependencies: [
        .package(path: "../../../acorn/AcornKit"),
    ],
    targets: [
        .target(
            name: "MatineeApp",
            dependencies: ["MatineeUI", "AcornKit"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-L", rustLib]),
                .linkedLibrary("matinee_ios"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("AudioToolbox"),
                .linkedFramework("CoreAudio"),
                .linkedFramework("VideoToolbox"),
            ]
        ),
        .target(
            name: "MatineeUI",
            dependencies: ["AcornKit", "MatineeClient"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .target(
            name: "MatineeClient",
            dependencies: ["MatineeClientFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .target(name: "MatineeClientFFI"),
    ]
)
