#!/usr/bin/env python3
"""Run with cargo run --locked -- --temporary --browser ./tests/start_page.py."""

import os
import re
import shutil
import sys
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import expect, sync_playwright


def test_page(browser, address):
    page = browser.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(4000)
    page.goto(address)
    expect(page.locator(".tile a")).to_have_count(5)

    page.locator("#customize").click()
    page.locator("#night").click()
    page.locator("#show-links").uncheck()
    page.keyboard.press("Escape")
    page.reload()
    expect(page.locator("body")).to_have_attribute("data-theme", "night")
    expect(page.locator("#shortcuts")).to_be_hidden()
    page.locator("#customize").click()
    page.locator("#show-links").check()
    page.locator("#lake").click()
    page.locator("#settings .primary").click()

    page.locator(".add").click()
    page.locator("#name").fill("첫 링크")
    page.locator("#url").fill("javascript:alert(1)")
    page.locator("#editor .primary").click()
    expect(page.locator("#editor")).to_be_visible()
    page.locator("#url").fill("example.org/한글")
    page.locator("#editor .primary").click()
    page.reload()
    link = page.get_by_role("link", name="첫 링크")
    expect(link).to_have_attribute("href", "https://example.org/%ED%95%9C%EA%B8%80")
    link.hover()
    page.get_by_role("button", name="첫 링크 수정").click()
    page.locator("#name").fill("수정한 링크")
    page.locator("#editor .primary").click()
    edited = page.get_by_role("link", name="수정한 링크")
    edited.hover()
    page.get_by_role("button", name="수정한 링크 수정").click()
    page.locator("#remove").click()
    expect(edited).to_have_count(0)
    page.locator("#undo").click()
    expect(edited).to_be_visible()

    for width, height in [(360, 640), (768, 550), (1024, 768), (1366, 850)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), width

    page.locator("#engine").click()
    page.locator("[data-provider=naver]").click()
    page.reload()
    query = page.locator("#query")
    expect(query).to_have_attribute("placeholder", re.compile("네이버.*"))
    # Intercept both navigation targets locally. No external search is sent.
    page.route("https://**/*", lambda route: route.fulfill(body="test", content_type="text/html"))
    query.fill("한글 & Rust")
    query.press("Enter")
    page.wait_for_url("https://search.naver.com/**")
    assert parse_qs(urlsplit(page.url).query)["query"] == ["한글 & Rust"]
    page.goto(address)
    query.fill("example.org")
    query.press("Enter")
    page.wait_for_url("https://example.org/")
    assert not errors, errors
    print("Start page checks passed")


if __name__ == "__main__":
    address = sys.argv[-1]
    assert address.startswith("http://127.0.0.1:")
    with sync_playwright() as playwright:
        chromium = playwright.chromium.launch(
            executable_path=os.getenv("CHROMIUM_BIN") or shutil.which("chromium"),
            chromium_sandbox=True,
        )
        test_page(chromium, address)
        chromium.close()
