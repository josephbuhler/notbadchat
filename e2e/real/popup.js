// Runs inside the app for popup.mjs and settings.mjs: makes an account and asks to be friends. The rest happens from outside.
(async () => {
  if (window.selftest) return;
  window.selftest = true;
  const { invoke } = window.__TAURI_INTERNALS__;
  const { link, me } = window.selftestConfig;
  const log = (text) => invoke("selftest_log", { text });
  try {
    await invoke("selftest_mock_devices");
    const until = async (f) => { for (;;) { const v = f(); if (v) return v; await new Promise((ok) => setTimeout(ok, 200)); } };
    const type = (label, text) => {
      const i = document.querySelector(`[aria-label="${label}"]`);
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(i, text);
      i.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const button = (name) => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === name && !b.disabled);
    await until(() => document.querySelector('[aria-label="Your name"]'));
    type("Your name", me);
    type("Your email", `${me.toLowerCase()}@example.com`);
    (await until(() => button("Start chatting"))).click();
    await until(() => button("Add a friend"));
    for (let n = 0; ; n++) {
      try { await invoke("api", { cmd: "add_friend", args: { link } }); break; } catch (e) { if (n > 60) throw e; await new Promise((ok) => setTimeout(ok, 500)); }
    }
    await log("READY");
  } catch (e) { await log(`FAIL ${e?.message ?? e}`); }
})();
