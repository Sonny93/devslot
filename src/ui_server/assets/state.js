export const KNOWN_UI_VERSION = 1;
export const FOCUSED_DELAY_MS = 5000;
export const UNFOCUSED_DELAY_MS = 30000;
export const REQUEST_TIMEOUT_MS = 10000;

export function nextDelay({ isHidden, hasFocus }) {
  if (isHidden) {
    return null;
  }
  return hasFocus ? FOCUSED_DELAY_MS : UNFOCUSED_DELAY_MS;
}

/**
 * Numbers every read of the state. A read that started before the last action
 * is stale: its answer must not replace what the action changed.
 */
export function createRequestLedger() {
  let counter = 0;
  let staleBefore = 0;
  let lastApplied = 0;
  return {
    begin() {
      counter += 1;
      return counter;
    },
    markAction() {
      staleBefore = counter;
    },
    isCurrent(requestNumber) {
      return requestNumber > staleBefore && requestNumber > lastApplied;
    },
    markApplied(requestNumber) {
      lastApplied = requestNumber;
    },
  };
}

/** What a failed read means for the page: null when the answer is usable. */
export function classifyAnswer(status, body) {
  if (body === null || typeof body !== "object") {
    return { kind: "unreachable" };
  }
  if (status === 503 && body.error === "listing_failed") {
    return { kind: "listing_failed", output: String(body.output ?? "") };
  }
  if (status === 503 && body.error === "outdated") {
    return { kind: "outdated" };
  }
  if (status !== 200 || body.ok !== true || body.result === null || typeof body.result !== "object") {
    return { kind: "unreachable" };
  }
  if (Number(body.result.ui_version) > KNOWN_UI_VERSION) {
    return { kind: "newer_version" };
  }
  return null;
}

export function bannerMessage(failure, lastReadClock) {
  const since = lastReadClock ? ` Dernière lecture réussie à ${lastReadClock}.` : "";
  switch (failure.kind) {
    case "listing_failed":
      return `ds ls a échoué.${since}`;
    case "outdated":
      return `devslot a été mis à jour : ds ui stop && ds ui start.${since}`;
    case "newer_version":
      return `Cette page est plus ancienne que le serveur : rechargez la page.${since}`;
    default:
      return `L'interface devslot ne répond plus.${since}`;
  }
}

export async function readState(fetchImpl, signal) {
  try {
    const response = await fetchImpl("/api/state", {
      headers: { "X-Devslot-UI": "1" },
      cache: "no-store",
      signal,
    });
    const body = await response.json().catch(() => null);
    return { status: response.status, body };
  } catch {
    return { status: 0, body: null };
  }
}

/**
 * Reads the state on a timer that follows the page's visibility and focus,
 * never two reads at once. `onState` and `onFailure` receive only answers
 * that are not stale.
 */
export function createPoller({ fetchImpl, ledger, onState, onFailure, readEnvironment }) {
  let timer = null;
  let isReading = false;

  function schedule() {
    clearTimeout(timer);
    timer = null;
    const delay = nextDelay(readEnvironment());
    if (delay !== null) {
      timer = setTimeout(refresh, delay);
    }
  }

  async function refresh() {
    clearTimeout(timer);
    timer = null;
    if (isReading || readEnvironment().isHidden) {
      return;
    }
    isReading = true;
    const requestNumber = ledger.begin();
    const answer = await readState(fetchImpl, AbortSignal.timeout(REQUEST_TIMEOUT_MS));
    isReading = false;
    if (!handle(requestNumber, answer)) {
      refresh();
      return;
    }
    schedule();
  }

  function handle(requestNumber, answer) {
    if (!ledger.isCurrent(requestNumber)) {
      return false;
    }
    const failure = classifyAnswer(answer.status, answer.body);
    if (failure !== null) {
      onFailure(failure);
      return true;
    }
    ledger.markApplied(requestNumber);
    onState(answer.body.result);
    return true;
  }

  return { refresh, schedule };
}

const pendingActions = new Map();

export function setPendingAction(instanceName, label) {
  pendingActions.set(instanceName, label);
}

export function clearPendingAction(instanceName) {
  pendingActions.delete(instanceName);
}

export function pendingSnapshot() {
  return [...pendingActions.entries()];
}

export function pendingActionOf(instanceName) {
  return pendingActions.get(instanceName) ?? null;
}
