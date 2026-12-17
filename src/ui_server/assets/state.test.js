import assert from "node:assert/strict";
import { test } from "node:test";

import {
  bannerMessage,
  classifyAnswer,
  createPoller,
  createRequestLedger,
  nextDelay,
} from "./state.js";

const GOOD_BODY = { ok: true, result: { ui_version: 1, read_at: "2026-12-17T12:00:00Z" } };

test("should read every 5 s with focus, every 30 s without, and never when hidden", () => {
  assert.equal(nextDelay({ isHidden: false, hasFocus: true }), 5000);
  assert.equal(nextDelay({ isHidden: false, hasFocus: false }), 30000);
  assert.equal(nextDelay({ isHidden: true, hasFocus: true }), null);
});

test("should ignore the answer of a read that started before the last action", () => {
  const ledger = createRequestLedger();
  const beforeAction = ledger.begin();
  ledger.markAction();
  const afterAction = ledger.begin();

  assert.equal(ledger.isCurrent(beforeAction), false);
  assert.equal(ledger.isCurrent(afterAction), true);
});

test("should ignore an answer older than the one already applied", () => {
  const ledger = createRequestLedger();
  const first = ledger.begin();
  const second = ledger.begin();
  ledger.markApplied(second);

  assert.equal(ledger.isCurrent(first), false);
});

test("should classify a usable answer as no failure", () => {
  assert.equal(classifyAnswer(200, GOOD_BODY), null);
});

test("should classify network errors, bad bodies and other statuses as unreachable", () => {
  assert.deepEqual(classifyAnswer(0, null), { kind: "unreachable" });
  assert.deepEqual(classifyAnswer(200, { ok: false }), { kind: "unreachable" });
  assert.deepEqual(classifyAnswer(429, { ok: false, error: "busy" }), { kind: "unreachable" });
});

test("should classify a listing failure with its output and an outdated server", () => {
  assert.deepEqual(classifyAnswer(503, { ok: false, error: "listing_failed", output: "boom" }), {
    kind: "listing_failed",
    output: "boom",
  });
  assert.deepEqual(classifyAnswer(503, { ok: false, error: "outdated" }), { kind: "outdated" });
});

test("should ask for a reload when the server speaks a newer version", () => {
  const body = { ok: true, result: { ui_version: 2 } };
  assert.deepEqual(classifyAnswer(200, body), { kind: "newer_version" });
});

test("should word each banner with the last successful read", () => {
  assert.match(bannerMessage({ kind: "unreachable" }, "12:00:00"), /ne répond plus.*12:00:00/);
  assert.match(bannerMessage({ kind: "listing_failed" }, ""), /ds ls a échoué/);
  assert.match(bannerMessage({ kind: "outdated" }, ""), /ds ui stop && ds ui start/);
  assert.match(bannerMessage({ kind: "newer_version" }, ""), /rechargez la page/);
});

function answerFetch(answers, environment) {
  return async () => {
    const answer = answers.shift();
    if (answers.length === 0) {
      environment.isHidden = true;
    }
    return { status: answer.status, json: async () => answer.body };
  };
}

function stateWith(marker) {
  return { status: 200, body: { ...GOOD_BODY, result: { ui_version: 1, marker } } };
}

test("should not apply a stale answer and read again at once", async () => {
  const ledger = createRequestLedger();
  const environment = { isHidden: false, hasFocus: true };
  const applied = [];
  const poller = createPoller({
    fetchImpl: answerFetch([stateWith("stale"), stateWith("fresh")], environment),
    ledger,
    readEnvironment: () => environment,
    onState: (state) => applied.push(state.marker),
    onFailure: () => assert.fail("no failure expected"),
  });
  const reading = poller.refresh();
  ledger.markAction();
  await reading;
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(applied, ["fresh"]);
});

test("should never run two reads at once", async () => {
  const ledger = createRequestLedger();
  const environment = { isHidden: false, hasFocus: true };
  let calls = 0;
  const poller = createPoller({
    fetchImpl: async () => {
      calls += 1;
      environment.isHidden = true;
      return { status: 200, json: async () => GOOD_BODY };
    },
    ledger,
    readEnvironment: () => environment,
    onState: () => {},
    onFailure: () => {},
  });
  await Promise.all([poller.refresh(), poller.refresh()]);
  assert.equal(calls, 1);
});
