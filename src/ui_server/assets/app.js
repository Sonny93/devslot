"use strict";

const REFRESH_DELAY_MS = 5000;
const REQUEST_TIMEOUT_MS = 10000;
const UNREACHABLE_TEXT =
  "Le serveur devslot ne répond plus. Relancez-le avec « ds ui start ».";
const BASE_TITLE = "devslot";

const machineElement = document.getElementById("machine");
const noticeElement = document.getElementById("notice");

function showNotice(text) {
  noticeElement.textContent = text;
  noticeElement.hidden = false;
}

function hideNotice() {
  noticeElement.textContent = "";
  noticeElement.hidden = true;
}

function showMachine(machine) {
  machineElement.textContent = machine;
  document.title = machine ? `${BASE_TITLE} · ${machine}` : BASE_TITLE;
}

async function fetchState() {
  const response = await fetch("/api/state", {
    headers: { "X-Devslot-UI": "1" },
    cache: "no-store",
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
  const envelope = await response.json();
  if (!envelope.ok || !envelope.result) {
    throw new Error(envelope.error || "failed");
  }
  return envelope.result;
}

async function refresh() {
  if (document.hidden) {
    setTimeout(refresh, REFRESH_DELAY_MS);
    return;
  }
  try {
    const state = await fetchState();
    showMachine(String(state.machine ?? ""));
    hideNotice();
  } catch {
    showNotice(UNREACHABLE_TEXT);
  } finally {
    setTimeout(refresh, REFRESH_DELAY_MS);
  }
}

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) {
    refresh();
  }
});

refresh();
