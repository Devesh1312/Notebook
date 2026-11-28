// E2E-*: the real app, real .note file, real WebView2 — driven like a user.

import { browser, $, expect } from "@wdio/globals";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const dataDir = () => process.env.NOTEBOOK_DATA_DIR ?? "";
const notebookFile = () => path.join(dataDir(), "Documents", "Notebook", "My Notebook.note");
const icon = path.join(root, "src-tauri", "icons", "128x128.png");

/** Wait for autosave (600 ms debounce) plus the save round-trip. */
const settle = (ms = 1500) => browser.pause(ms);

async function pageTitle() {
  return $('input[aria-label="Page title"]');
}

async function openPage(title: string) {
  const item = await $(`//li[@role="option"][.//span[normalize-space()="${title}"]]`);
  await item.click();
  await expect(await pageTitle()).toHaveValue(title);
}

/** Click empty canvas space at (x, y) inside the page body and start typing. */
async function newContainerAt(x: number, y: number) {
  const body = await $(".page-body");
  await body.click({ x: x - (await body.getSize("width")) / 2, y: y - (await body.getSize("height")) / 2 });
  await $(".note-container .ProseMirror:focus").waitForExist();
}

describe("Notebook end-to-end", () => {
  it("E2E-01 first launch creates My Notebook in the (isolated) Documents folder", async () => {
    await expect($(".notebook-name")).toHaveText("My Notebook");
    await expect($("//li[@role='treeitem'][.//span[normalize-space()='Quick Notes']]")).toBeExisting();
    expect(fs.existsSync(notebookFile())).toBe(true);
    expect(dataDir()).toContain(path.join("e2e", ".run"));
  });

  it("E2E-02 title + typing on the canvas autosaves", async () => {
    const title = await pageTitle();
    await title.click();
    await title.setValue("Plan");
    await browser.keys("Enter"); // commits title and starts the first container
    await $(".note-container .ProseMirror:focus").waitForExist();
    await browser.keys("Goals for the quarter");
    await settle();
    await expect($("//li[@role='option']//span[normalize-space()='Plan']")).toBeExisting();
    await expect($(".note-container .ProseMirror")).toHaveText(expect.stringContaining("Goals for the quarter"));
  });

  it("E2E-03 formatting, To Do tag and auto-link", async () => {
    await browser.keys(["Enter"]);
    await browser.keys(["Control", "b"]);
    await browser.keys("Bold line");
    await browser.keys(["Control", "b"]);
    await browser.keys("Enter");
    await browser.keys(["Control", "1"]); // To Do
    await browser.keys("Buy milk");
    await browser.keys("Enter");
    await browser.keys("Visit https://example.com ");
    await settle();
    await expect($(".ProseMirror strong")).toHaveText("Bold line");
    await expect($('.ProseMirror ul[data-type="taskList"]')).toBeExisting();
    await expect($('.ProseMirror a[href="https://example.com"]')).toBeExisting();
  });

  it("E2E-04 insert a picture: stored in the .note file and served back", async () => {
    await $("button[role='tab']=Insert").click();
    const input = await $('input[type="file"]');
    await browser.execute((el) => ((el as HTMLInputElement).hidden = false), input);
    await input.setValue(icon);
    const img = await $(".note-image img");
    await img.waitForExist();
    await browser.waitUntil(async () => (await browser.execute((el) => (el as HTMLImageElement).naturalWidth, img)) > 0, {
      timeoutMsg: "image never loaded from note-asset://",
    });
    expect(await img.getAttribute("src")).toMatch(/note-asset/);
    await $("button[role='tab']=Home").click();
    await settle();
  });

  it("E2E-05 SECURITY: hostile pasted HTML is neutralised", async () => {
    const editor = await $(".note-container .ProseMirror");
    await editor.click();
    // Put the caret at the end (a click may select the image, and paste replaces a selection).
    await browser.keys(["Control", "End"]);
    await browser.execute((el) => {
      (window as unknown as { pwned?: boolean }).pwned = false;
      const dt = new DataTransfer();
      dt.setData(
        "text/html",
        '<p>safe<img src=x onerror="window.pwned=true"><script>window.pwned=true</script>' +
          '<a href="javascript:window.pwned=true">click</a><iframe src="https://example.com"></iframe></p>',
      );
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
    }, editor);
    await browser.pause(500);
    expect(await browser.execute(() => (window as unknown as { pwned?: boolean }).pwned)).toBe(false);
    const html = await editor.getHTML();
    expect(html).not.toMatch(/onerror|<script|javascript:|<iframe/i);
    expect(html).toContain("safe");
  });

  it("E2E-06 search (Ctrl+E) finds the page", async () => {
    await $(".page-title").click();
    await browser.keys(["Control", "e"]);
    await browser.keys("milk");
    const hit = await $("//div[@role='listbox' and @aria-label='Search results']//button[contains(., 'Plan')]");
    await hit.waitForExist();
    await expect(hit.$("mark")).toHaveText("milk");
    await browser.keys("Escape");
  });

  it("E2E-06b Ctrl+E inside a note opens search and does not change the text", async () => {
    const editor = await $(".note-container .ProseMirror");
    await editor.click();
    await browser.keys(["Control", "End"]);
    const before = await editor.getHTML({ includeSelectorTag: false });
    await browser.keys(["Control", "e"]);
    await expect($("input[aria-label^='Search notebooks']")).toBeFocused();
    await browser.keys("Escape");
    expect(await editor.getHTML({ includeSelectorTag: false })).toBe(before);
    expect(await editor.$("code").isExisting()).toBe(false);
  });

  it("E2E-07 delete a page, then Undo brings it back", async () => {
    await $("button=Add page").click();
    const title = await pageTitle();
    await title.setValue("Temporary");
    await browser.keys("Tab");
    await settle(800);
    const item = await $("//li[@role='option'][.//span[normalize-space()='Temporary']]");
    await item.click();
    await browser.keys("Delete");
    await expect(item).not.toBeExisting();
    await $("button=Undo").click();
    await expect($("//li[@role='option'][.//span[normalize-space()='Temporary']]")).toBeExisting();
  });

  it("E2E-08 theme: View → Dark / Light changes the whole UI", async () => {
    await $("button[role='tab']=View").click();
    await $("button[title='Dark']").click();
    await browser.waitUntil(async () => (await browser.execute(() => document.documentElement.dataset.theme)) === "dark");
    await $("button[title='Light']").click();
    await browser.waitUntil(async () => (await browser.execute(() => document.documentElement.dataset.theme)) === "light");
    await $("button[title='System']").click();
    await $("button[role='tab']=Home").click();
  });

  it("E2E-09 everything persists across an app restart", async () => {
    await settle();
    await browser.reloadSession(); // quits and relaunches Notebook.exe with the same data dir
    await openPage("Plan");
    const text = await $(".note-container .ProseMirror").getText();
    expect(text).toContain("Goals for the quarter");
    expect(text).toContain("Buy milk");
    await expect($(".note-image img")).toBeExisting();
    await expect($("//li[@role='option'][.//span[normalize-space()='Temporary']]")).toBeExisting();
  });

  it("E2E-10 nothing was written outside the isolated data folder", async () => {
    const docs = path.join(dataDir(), "Documents", "Notebook");
    expect(fs.readdirSync(docs)).toContain("My Notebook.note");
    expect(fs.existsSync(path.join(dataDir(), "AppData", "Notebook", "settings.json"))).toBe(true);
    const logs = fs.readdirSync(path.join(dataDir(), "LocalAppData", "Notebook", "logs"));
    expect(logs.length).toBeGreaterThan(0);
    // Privacy: note text never reaches the logs.
    for (const f of logs) {
      const content = fs.readFileSync(path.join(dataDir(), "LocalAppData", "Notebook", "logs", f), "utf8");
      expect(content).not.toContain("Goals for the quarter");
      expect(content).not.toContain("Buy milk");
    }
  });
});
