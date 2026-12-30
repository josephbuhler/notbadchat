// Runs inside the app for settings.mjs, after popup.js made the account. Opens every page of Settings and says where the menu is, so that a real mouse can use it.
(async () => {
  if (window.settingstest) return;
  window.settingstest = true;
  const { invoke } = window.__TAURI_INTERNALS__;
  const log = (text) => invoke("selftest_log", { text });
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const until = async (what, f, secs = 60) => { for (const end = Date.now() + secs * 1000; Date.now() < end; await wait(200)) { const v = await f(); if (v) return v; } throw new Error(`timed out: ${what}`); };
  const button = (name) => [...document.querySelectorAll("dialog button")].find((b) => b.textContent.trim().startsWith(name) && !b.disabled);
  const friend = async () => (await invoke("api", { cmd: "friends", args: {} })).find((f) => f.state === "friend");
  /** Stays long enough for a picture from outside. Nothing may stick out of the window or need a sideways scroll. */
  const show = async (name) => {
    await wait(500);
    const d = document.querySelector(".settings").getBoundingClientRect(), body = document.querySelector(".settings .body");
    const ok = d.left >= 0 && d.right <= innerWidth && d.bottom <= innerHeight && body.scrollWidth <= body.clientWidth;
    await log(`${ok ? "FITS" : "FAIL does not fit:"} ${name} ${Math.round(d.width)}x${Math.round(d.height)} in ${innerWidth}x${innerHeight}`);
    await log(`PAGE ${name}`);
    await wait(7000);
  };
  try {
    // Refused until the account is made.
    await until("a friend", () => friend().catch(() => null), 100);
    await log(`STYLED ${CSS.supports("appearance: base-select")}`);
    (await until("Settings", () => document.querySelector('[aria-label="Settings"]'))).click();
    await until("the first page", () => button("You"));
    await show("you");
    for (const [page, name] of [["Look and sound", "look"], ["Privacy", "privacy"], ["Backup", "backup"], ["Updates", "updates"], ["Your AIs", "ais"]]) { button(page).click(); await show(name); }
    (await until("Claude", () => button("Claude"))).click();
    await show("claude");
    const s = document.querySelector('select[aria-label="Claude and Maya"]'), b = s.getBoundingClientRect();
    const [x, y] = [b.left + b.width / 2, b.top + b.height / 2].map(Math.round);
    // On the screen for Windows, and inside the window for a Mac, whose web view counts screenY from elsewhere.
    await log(`MENU ${Math.round((screenX + x) * devicePixelRatio)} ${Math.round((screenY + y) * devicePixelRatio)} ${x} ${y}`);
    await until("the mouse and keys to choose", async () => Object.values((await friend()).ais).some((x) => x.send === "ask"), 60);
    await log(`CHOSEN ${s.value}`);
    button("Look and sound").click();
    (await until("Dark", () => button("Dark"))).click();
    await until("dark", () => document.documentElement.dataset.theme === "dark");
    button("Your AIs").click();
    (await until("Claude", () => button("Claude"))).click();
    await show("claude-dark");
    await log("DONE");
  } catch (e) { await log(`FAIL ${e?.message ?? e}`); }
})();
