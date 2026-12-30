// Runs inside the packaged app for the "Updates" workflow. The old version sets up an account and presses
// "Restart to update". The new version, which starts by itself, checks that everything is still there.
(async () => {
  if (window.selftest) return;
  window.selftest = true;
  const { invoke } = window.__TAURI_INTERNALS__;
  const log = (t) => invoke("selftest_log", { text: t });
  const api = (cmd, args = {}) => invoke("api", { cmd, args });
  async function until(what, f, secs = 90) {
    for (const end = Date.now() + secs * 1000; Date.now() < end; await new Promise((ok) => setTimeout(ok, 250))) {
      const v = await f();
      if (v) return v;
    }
    throw new Error(`timed out: ${what}. On screen: ${document.body.innerText.slice(0, 300)}`);
  }
  const button = (name) => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === name && !b.disabled);
  function type(label, text) {
    const i = document.querySelector(`[aria-label="${label}"]`);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, text);
    i.dispatchEvent(new Event("input", { bubbles: true }));
  }
  try {
    await until("a screen", () => button("Add a friend") || document.querySelector('[aria-label="Your name"]'));
    if (!button("Add a friend")) {
      type("Your name", "Sam");
      type("Your email", "sam@example.com");
      await until("the start button", () => button("Start chatting")?.click() ?? button("Add a friend"));
      const ai = await api("add_ai", { name: "Codex" });
      localStorage.setItem("kept", "yes");
      const link = (await until("the link", () => api("invite").catch(() => null))).link;
      await log(`BEFORE ${JSON.stringify({ link, ais: (await api("ais")).length })}`);
      await log(`KEY ${(await api("ais"))[0].key}`);
      (await until("the update button", () => button("Restart to update"))).click();
      await log("PRESSED");
      await until("the app to close", () => document.querySelector(".error"), 60);
      throw new Error(document.querySelector(".error").textContent);
    }
    const { me } = await api("state");
    const link = (await until("the link", () => api("invite").catch(() => null))).link;
    await log(`AFTER ${JSON.stringify({ name: me.name, kept: localStorage.getItem("kept"), link, ais: (await api("ais")).length })}`);
    document.querySelector('[aria-label="Settings"]').click();
    (await until("the Updates page", () => button("Updates"))).click();
    (await until("the check button", () => button("Check for updates"))).click();
    await until("no newer version", () => /Version [\d.]+ is the newest/.test(document.body.innerText), 30);
    await log("DONE");
  } catch (e) { await log(`FAIL ${e?.message ?? e}`); }
})();
