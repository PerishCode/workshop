// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Workshop", platforms: [.macOS(.v14)],
    products: [
        .library(name: "WorkshopCore", targets: ["WorkshopCore"]),
        .executable(name: "WorkshopApp", targets: ["WorkshopApp"]),
    ],
    targets: [
        .target(name: "WorkshopCore"), .executableTarget(name: "WorkshopApp", dependencies: ["WorkshopCore"]),
        .testTarget(name: "WorkshopTests", dependencies: ["WorkshopCore"]),
    ])
