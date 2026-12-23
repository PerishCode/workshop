// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Workshop",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "WorkshopKit", targets: ["WorkshopKit"]),
        .library(name: "WorkshopUI", targets: ["WorkshopUI"]),
        .library(name: "WorkshopFeatures", targets: ["WorkshopFeatures"]),
        .executable(name: "WorkshopApp", targets: ["WorkshopApp"]),
    ],
    targets: [
        .target(name: "WorkshopKit"),
        .target(name: "WorkshopUI"),
        .target(name: "WorkshopFeatures", dependencies: ["WorkshopKit", "WorkshopUI"]),
        .executableTarget(
            name: "WorkshopApp",
            dependencies: ["WorkshopKit", "WorkshopUI", "WorkshopFeatures"]
        ),
        .testTarget(
            name: "WorkshopKitTests",
            dependencies: ["WorkshopKit"]
        ),
        .testTarget(
            name: "WorkshopUITests",
            dependencies: ["WorkshopUI"]
        ),
        .testTarget(
            name: "WorkshopFeaturesTests",
            dependencies: ["WorkshopFeatures", "WorkshopKit", "WorkshopUI"]
        ),
    ]
)
