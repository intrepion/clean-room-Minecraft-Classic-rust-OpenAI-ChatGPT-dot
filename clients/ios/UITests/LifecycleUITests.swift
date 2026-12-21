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
    func testCancelRestoreKeepsLiveEdit() async throws {
        let app = launchRestoreProbe()
        let target = app.buttons["break-block"]
        XCTAssertEqual(target.value as? String, "Block in reach")
        target.tap()

        let alert = openRestoreConfirmation(app)
        alert.buttons["Cancel"].tap()
        XCTAssertTrue(alert.waitForNonExistence(timeout: 10))
        XCTAssertTrue(target.isHittable)
        try await background(app)
    }

    @MainActor
    func testConfirmRestoreReplacesIsland() async throws {
        let app = launchRestoreProbe()
        let alert = openRestoreConfirmation(app)
        alert.buttons["Replace island"].tap()
        XCTAssertTrue(alert.waitForNonExistence(timeout: 10))
        XCTAssertTrue(app.staticTexts["Island restored."].waitForExistence(timeout: 10))
        XCTAssertEqual(app.buttons["break-block"].value as? String, "Block in reach")
        // Leave the app foregrounded; the harness checks the replacement
        // before it deliberately exercises a separate fresh launch.
    }

    @MainActor
    func testRelaunchRestoredIsland() async throws {
        let app = launchRestoreProbe()
        XCTAssertEqual(app.buttons["break-block"].value as? String, "Block in reach")
        try await background(app)
    }

    @MainActor
    private func launchRestoreProbe() -> XCUIApplication {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.intrepion.ochrereach")
        XCTAssertEqual(app.state, .notRunning)
        app.launchArguments = ["--restore-confirmation-fixture"]
        app.launch()
        XCTAssertTrue(app.buttons["restore-backup"].waitForExistence(timeout: 15))
        return app
    }

    @MainActor
    private func openRestoreConfirmation(_ app: XCUIApplication) -> XCUIElement {
        app.buttons["restore-backup"].tap()
        let alert = app.alerts["Replace this island?"]
        XCTAssertTrue(alert.waitForExistence(timeout: 10))
        XCTAssertTrue(alert.buttons["Cancel"].isHittable)
        XCTAssertTrue(alert.buttons["Replace island"].isHittable)
        return alert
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
        try await background(app)
    }

    @MainActor
    private func background(_ app: XCUIApplication) async throws {
        XCUIDevice.shared.press(.home)
        for _ in 0..<48 {
            if app.state == .runningBackground || app.state == .runningBackgroundSuspended { return }
            try await Task.sleep(for: .milliseconds(250))
        }
        XCTFail("Home did not background the app.")
    }
}
