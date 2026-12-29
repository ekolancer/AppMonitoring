const revisionId = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}:\d{1,19}$/i;

async function readResultEvents(response, onEvent, onActivity) {
  if (!response.ok || !/^text\/event-stream(?:\s*;|$)/i.test(response.headers.get("content-type") || "") || !response.body) {
    throw new Error("Stream monitoring tidak tersedia.");
  }
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let pending = "";
  let event;
  let id;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return;
      onActivity();
      pending += decoder.decode(value, { stream: true });
      let newline;
      while ((newline = pending.indexOf("\n")) >= 0) {
        const line = pending.slice(0, newline).replace(/\r$/, "");
        pending = pending.slice(newline + 1);
        if (line.length > 1024) throw new Error("Frame monitoring terlalu besar.");
        if (line === "") {
          if (revisionId.test(id || "") && (event === "revision" || event === "resync")) onEvent(id);
          event = undefined;
          id = undefined;
        } else if (line.startsWith("event:")) {
          event = line.slice(6).trim();
        } else if (line.startsWith("id:")) {
          id = line.slice(3).trim();
        }
      }
      if (pending.length > 1024) throw new Error("Frame monitoring terlalu besar.");
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

export function startMonitoringUpdates({
  open, getRevision, refresh, isVisible, signal, onLiveChange,
  pollMs = 5000, reconnectMs = 1000, idleMs = 25000,
}) {
  if (signal.aborted) return;
  let connected = false;
  let announced = null;
  let retryDelay = reconnectMs;
  let retry;
  let active;
  let pendingResults = false;
  let pendingStatus = false;
  let updating = false;

  async function update(results, status = false) {
    if (signal.aborted || !isVisible()) return;
    pendingResults ||= results;
    pendingStatus ||= status;
    if (updating) return;
    updating = true;
    try {
      while ((pendingResults || pendingStatus) && !signal.aborted && isVisible()) {
        const options = { includeResults: pendingResults, includeStatus: pendingStatus };
        pendingResults = false;
        pendingStatus = false;
        await refresh(options);
      }
    } finally {
      updating = false;
    }
  }

  async function connect() {
    if (signal.aborted) return;
    active = new AbortController();
    let idle;
    const activity = () => {
      clearTimeout(idle);
      idle = setTimeout(() => active.abort(), idleMs);
    };
    activity();
    try {
      const response = await open({ signal: active.signal, since: getRevision() });
      await readResultEvents(response, (revision) => {
        if (signal.aborted || active.signal.aborted) return;
        if (!connected) onLiveChange?.(true);
        connected = true;
        announced = revision;
        retryDelay = reconnectMs;
        if (revision !== getRevision()) void update(true);
      }, activity);
    } catch {
      // The same revision-aware refresh remains available over ordinary HTTP.
    } finally {
      clearTimeout(idle);
      active.abort();
      const wasConnected = connected;
      connected = false;
      if (!signal.aborted) {
        if (wasConnected) {
          onLiveChange?.(false);
          void update(true);
        }
        retry = setTimeout(connect, retryDelay);
        retryDelay = Math.min(retryDelay * 2, 30000);
      }
    }
  }

  const timer = setInterval(() => {
    void update(!connected || announced !== getRevision(), true);
  }, pollMs);
  signal.addEventListener("abort", () => {
    active?.abort();
    clearInterval(timer);
    clearTimeout(retry);
  }, { once: true });
  void connect();
}
