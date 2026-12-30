// Runs in the popup of a "selftest" build, and says how its copy of the picture connects.
(() => {
  const log = (v) => window.__TAURI_INTERNALS__.invoke("selftest_log", { text: `COPY ${JSON.stringify(v)}` });
  const ways = (d) => d?.sdp.match(/a=candidate:.*/g) ?? [];
  const Real = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Real { constructor(...a) {
    super(...a);
    this.addEventListener("connectionstatechange", () => log({ connection: this.connectionState }));
    setTimeout(async () => log({
      signaling: this.signalingState, connection: this.connectionState, gathering: this.iceGatheringState, mine: ways(this.localDescription), theirs: ways(this.remoteDescription),
      pairs: [...(await this.getStats()).values()].filter((s) => s.type === "candidate-pair").map((s) => `${s.state} sent ${s.requestsSent} got ${s.responsesReceived} asked ${s.requestsReceived}`),
    }), 8000);
  } };
})();
