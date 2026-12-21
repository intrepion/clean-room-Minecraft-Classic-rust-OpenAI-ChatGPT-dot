import XCTest

final class LifecycleUITests: XCTestCase {
    @MainActor
    func testBreakAndBackground() async throws {
        try await tapAndBackground("break-block")
    }

    @MainActor
    func testPlaceAfterRelaunch() async throws {
        try await tapAndBackground("place-block")
    }

    @MainActor
    private func tapAndBackground(_ identifier: String) async throws {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.intrepion.ochrereach")
        XCTAssertEqual(app.state, .notRunning, "Each phase must start in a fresh process.")
        app.launch()
        let button = app.buttons[identifier]
        XCTAssertTrue(button.waitForExistence(timeout: 15))
        XCTAssertTrue(button.isHittable)
        XCTAssertTrue(app.buttons["export-backup"].isHittable,
                      "The Files backup action must be available on the terrain view.")
        XCTAssertTrue(app.buttons["restore-backup"].isHittable,
                      "The Files restore action must be available on the terrain view.")
        if identifier == "break-block" {
            XCTAssertEqual(button.value as? String, "Block in reach")
        } else {
            let material = app.buttons["select-material"]
            XCTAssertTrue(material.isHittable)
            XCTAssertEqual(material.value as? String, "Ochre")
            for name in ["Clay", "Chalk", "Timber", "Teal", "Ochre", "Clay", "Chalk", "Timber"] {
                material.tap()
                XCTAssertEqual(material.value as? String, name)
            }
        }
        button.tap()
        XCUIDevice.shared.press(.home)
        for _ in 0..<48 {
            if app.state == .runningBackground || app.state == .runningBackgroundSuspended { return }
            try await Task.sleep(for: .milliseconds(250))
        }
        XCTFail("Home did not background the app.")
    }
}
