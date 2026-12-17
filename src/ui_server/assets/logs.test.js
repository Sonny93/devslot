import assert from "node:assert/strict";
import { test } from "node:test";

import { logAvailabilityOf, logOutcomeOf, logTextOf, logsPath, readLogs } from "./logs.js";

const RUNNING = { name: "app-1", app: { state: "running" } };

test("should join the lines of the journal with line breaks for the clipboard", () => {
  assert.equal(logTextOf(["a", "b", ""]), "a\nb\n");
});

test("should encode the instance name in the logs path", () => {
  assert.equal(logsPath("app-1"), "/api/instances/app-1/logs");
  assert.equal(logsPath("a/b"), "/api/instances/a%2Fb/logs");
});

test("should show no journal section for an instance without an app", () => {
  assert.equal(logAvailabilityOf({ name: "x" }), "none");
});

test("should say devslot has no journal for an app running outside devslot", () => {
  const foreign = { name: "x", app: { state: "stopped" }, ports: [{ kind: "web", port: 3000 }], other_listeners: [{ port: 3000, pid: 1, comm: "node" }] };
  assert.equal(logAvailabilityOf(foreign), "out_of_devslot");
});

test("should read the journal of an app devslot runs, or whose state is unknown", () => {
  assert.equal(logAvailabilityOf(RUNNING), "readable");
  assert.equal(logAvailabilityOf({ name: "x", app: null }), "readable");
});

test("should return the lines of a successful answer", () => {
  const outcome = logOutcomeOf("app-1", 200, { ok: true, result: { lines: ["one", "two"] } });
  assert.deepEqual(outcome, { kind: "ready", lines: ["one", "two"] });
});

test("should return an empty journal as ready with no line", () => {
  assert.deepEqual(logOutcomeOf("app-1", 200, { ok: true, result: { lines: [] } }), { kind: "ready", lines: [] });
});

test("should read a lost connection as an error, never as an empty journal", () => {
  assert.equal(logOutcomeOf("app-1", 0, null).kind, "error");
  assert.equal(logOutcomeOf("app-1", 200, { ok: true, result: { lines: "no" } }).kind, "error");
});

test("should name the cause of a refused read", () => {
  assert.match(logOutcomeOf("app-1", 404, { ok: false, error: "unknown_instance" }).message, /app-1 n'existe plus/);
  assert.match(logOutcomeOf("app-1", 503, { ok: false, error: "outdated" }).message, /ds ui stop && ds ui start/);
  assert.match(logOutcomeOf("app-1", 429, { ok: false, error: "busy" }).message, /occupé/);
});

test("should send the page header and no cache for a read", async () => {
  const calls = [];
  const fetchImpl = async (path, options) => {
    calls.push({ path, headers: options.headers, cache: options.cache });
    return { status: 200, json: async () => ({ ok: true, result: { lines: ["x"] } }) };
  };

  const outcome = await readLogs(fetchImpl, "app-1");

  assert.equal(outcome.kind, "ready");
  assert.deepEqual(calls, [{ path: "/api/instances/app-1/logs", headers: { "X-Devslot-UI": "1" }, cache: "no-store" }]);
});

test("should turn a failing fetch into an error", async () => {
  const outcome = await readLogs(async () => {
    throw new TypeError("network");
  }, "app-1");

  assert.equal(outcome.kind, "error");
});
