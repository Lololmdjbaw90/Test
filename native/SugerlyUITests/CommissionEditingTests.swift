import XCTest

final class CommissionEditingTests: XCTestCase {
    func testCommunityFeedSwipesStopAtBothEnds() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["--polish-ui-test", "--design-preview", "--preview-community"]
        app.launch()
        let first = app.buttons["For you"].firstMatch
        let next = app.buttons["Following"].firstMatch
        let last = app.buttons["Saved"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 12))
        func swipe(from: XCUIElement, to: XCUIElement) {
            let center = CGVector(dx: 0.5, dy: 0.5)
            from.coordinate(withNormalizedOffset: center).press(forDuration: 0.06, thenDragTo: to.coordinate(withNormalizedOffset: center))
        }
        XCTAssertTrue(first.isSelected)
        swipe(from: first, to: last)
        XCTAssertTrue(first.isSelected)
        swipe(from: last, to: first)
        XCTAssertTrue(next.isSelected)
        swipe(from: first, to: last)
        XCTAssertTrue(first.isSelected)
        last.tap()
        XCTAssertTrue(last.isSelected)
        swipe(from: last, to: first)
        XCTAssertTrue(last.isSelected)
    }

    func testEnthusiasticCommentAndBannerAboveSheet() {
        let app = XCUIApplication()
        app.launchArguments = ["--polish-ui-test", "--design-preview", "--preview-toast"]
        app.launch()
        let open = app.buttons["Open comments"]
        XCTAssertTrue(open.waitForExistence(timeout: 10))
        open.tap()
        let check = app.buttons["Check comment"]
        XCTAssertTrue(check.waitForExistence(timeout: 5))
        check.tap()
        let banner = app.staticTexts["Excited comment allowed"]
        XCTAssertTrue(banner.waitForExistence(timeout: 3))
        XCTAssertTrue(banner.isHittable)
        XCTAssertTrue(check.isHittable)
    }

    func testListingRatingSwitchesBetweenGeneralAndNSFW() {
        let app = XCUIApplication()
        app.launchArguments = ["--polish-ui-test", "--design-preview", "--preview-commission"]
        app.launch()
        let general = app.buttons["content-rating-general"]
        let sensitive = app.buttons["content-rating-nsfw"]
        XCTAssertTrue(general.waitForExistence(timeout: 10))
        sensitive.tap()
        XCTAssertTrue(sensitive.isSelected)
        XCTAssertFalse(general.isSelected)
        general.tap()
        XCTAssertTrue(general.isSelected)
        XCTAssertFalse(sensitive.isSelected)
    }

    func testDeletingSamplesAndFocusedPriceRowsKeepsEditorAlive() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["--polish-ui-test", "--design-preview", "--preview-commission"]
        app.launch()
        let removePhotos = app.buttons.matching(identifier: "Remove sample")
        XCTAssertTrue(removePhotos.firstMatch.waitForExistence(timeout: 10))
        XCTAssertEqual(removePhotos.count, 3)
        removePhotos.element(boundBy: 1).tap()
        XCTAssertEqual(removePhotos.count, 2)
        removePhotos.firstMatch.tap()
        XCTAssertEqual(removePhotos.count, 1)
        removePhotos.firstMatch.tap()
        XCTAssertEqual(removePhotos.count, 0)
        let rows = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'commission-remove-tier-'"))
        for _ in 0..<4 where !rows.firstMatch.isHittable { app.swipeUp() }
        let names = app.textFields.matching(identifier: "Size name (e.g. Headshot)")
        let first = names.firstMatch
        XCTAssertTrue(first.isHittable)
        first.tap()
        first.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 6))
        rows.firstMatch.tap()
        XCTAssertEqual(names.count, 2)
        XCTAssertEqual(names.firstMatch.value as? String, "Colour")
        names.firstMatch.tap()
        names.firstMatch.typeText(" edited")
        XCTAssertTrue((names.firstMatch.value as? String ?? "").contains("edited"))
        rows.firstMatch.tap()
        XCTAssertEqual(names.count, 1)
        XCTAssertEqual(names.firstMatch.value as? String, "Portrait")
        app.swipeUp()
        let addSize = app.buttons["Add a size"]
        XCTAssertTrue(addSize.waitForExistence(timeout: 3))
        for _ in 0..<3 where !addSize.isHittable { app.swipeUp() }
        addSize.tap()
        XCTAssertEqual(names.count, 2)
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "commission-after-deletions"; shot.lifetime = .keepAlways; add(shot)
    }
}
