import XCTest

final class LifecycleUITests: XCTestCase {
    @MainActor
    func testBreakAndBackground() async throws {
        try await tapAndBackground("break-block", checkBackupCancellation: true)
    }

    @MainActor
    func testPlaceAfterRelaunch() async throws {
        try await tapAndBackground("place-block")
    }

    @MainActor
    private func tapAndBackground(_ identifier: String, checkBackupCancellation: Bool = false) async throws {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.intrepion.ochrereach")
        XCTAssertEqual(app.state, .notRunning, "Each phase must start in a fresh process.")
        app.launch()
        let button = app.buttons[identifier]
        XCTAssertTrue(button.waitForExistence(timeout: 15))
        XCTAssertTrue(button.isHittable)
        XCTAssertTrue(app.buttons["export-backup"].isHittable,
                      "The Files backup action must be available on the terrain view.")
        if checkBackupCancellation {
            try await cancelAndReopenBackup(in: app)
        }
        button.tap()
        XCUIDevice.shared.press(.home)
        for _ in 0..<48 {
            if app.state == .runningBackground || app.state == .runningBackgroundSuspended { return }
            try await Task.sleep(for: .milliseconds(250))
        }
        XCTFail("Home did not background the app.")
    }

    @MainActor
    private func cancelAndReopenBackup(in app: XCUIApplication) async throws {
        let backup = app.buttons["export-backup"]
        let files = XCUIApplication(bundleIdentifier: "com.apple.DocumentsApp")
        for _ in 0..<2 {
            XCTAssertTrue(backup.isHittable)
            backup.tap()
            let inGame = app.buttons["Cancel"].firstMatch
            let inFiles = files.buttons["Cancel"].firstMatch
            // The remote Files UI can start significantly later than the tap
            // on a cold hosted simulator. Check its actual process first.
            if inFiles.waitForExistence(timeout: 25) && inFiles.isHittable {
                inFiles.tap()
            } else if inGame.waitForExistence(timeout: 8) && inGame.isHittable {
                inGame.tap()
            } else {
                XCTFail("Files picker never exposed a tappable Cancel button.")
                return
            }
            for _ in 0..<40 {
                if backup.isHittable { break }
                try await Task.sleep(for: .milliseconds(250))
            }
            XCTAssertTrue(backup.isHittable, "Cancel did not return to the terrain controls.")
        }
        print("Files picker: canceled and reopened through the production Backup button.")
    }
}
