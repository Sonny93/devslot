import assert from "node:assert/strict";
import { test } from "node:test";

import {
  actionPath,
  blockedByOf,
  hasOwnServices,
  menuEntriesOf,
  openTargetOf,
  outcomeOf,
  postAction,
  primaryActionOf,
  stopAllDescription,
} from "./actions.js";

function instance(overrides = {}) {
  return {
    name: "app-feature",
    ports: [{ var: "PORT", port: 20100, kind: "web", url: "http://localhost:20100" }],
    app_url: "http://app-feature-3f2a.localhost:20100",
    other_listeners: [],
    sessions: [],
    app: { state: "running", since: null },
    ...overrides,
  };
}

function withState(state, extra = {}) {
  return instance({ app: { state, since: null }, ...extra });
}

test("should offer Ouvrir when the app runs and has an address", () => {
  const primary = primaryActionOf(withState("running"));

  assert.equal(primary.kind, "open");
  assert.equal(primary.target.isTunneler, false);
});

test("should offer no Ouvrir without an address", () => {
  assert.equal(primaryActionOf(withState("running", { app_url: null })).kind, "none");
});

test("should open through the Tunneler link of the instance when it has one", () => {
  const target = openTargetOf(instance({ tunneler: { url: "tunneler://ds/vega/3f2a", command: "x" } }));

  assert.deepEqual(target, { href: "tunneler://ds/vega/3f2a", isTunneler: true });
});

test("should never open a tunneler link of another scheme", () => {
  const target = openTargetOf(instance({ tunneler: { url: "javascript:alert(1)" } }));

  assert.equal(target.isTunneler, false);
});

test("should never link an address outside localhost", () => {
  assert.equal(openTargetOf(instance({ app_url: "http://evil.example:80" })), null);
});

test("should show a disabled waiting button while the app starts", () => {
  assert.deepEqual(primaryActionOf(withState("starting")), { kind: "waiting", label: "Démarrage…" });
});

test("should offer Démarrer for a stopped app and Redémarrer for a failed one", () => {
  assert.equal(primaryActionOf(withState("stopped")).id, "start");
  assert.equal(primaryActionOf(withState("failed")).id, "restart");
});

test("should offer only Ouvrir for an app started outside devslot", () => {
  const foreign = withState("stopped", { other_listeners: [{ port: 20100, pid: 42, comm: "node" }] });

  assert.equal(primaryActionOf(foreign).kind, "open");
});

test("should offer Démarrer les services without an app but with own services", () => {
  const noApp = instance({ app: undefined, services: [{ name: "db", image: "postgres", running: false }] });

  assert.deepEqual(primaryActionOf(noApp), { kind: "action", id: "start", label: "Démarrer les services" });
  assert.equal(primaryActionOf(instance({ app: undefined, services: [] })).kind, "none");
});

test("should offer nothing when systemd did not answer", () => {
  assert.equal(primaryActionOf(instance({ app: null })).kind, "none");
});

test("should count own services from services, or from non shared service ports when absent", () => {
  assert.equal(hasOwnServices(instance({ services: [{ name: "db" }] })), true);
  assert.equal(hasOwnServices(instance({ services: [] })), false);
  assert.equal(hasOwnServices(instance({ ports: [{ kind: "service", port: 1 }] })), true);
  assert.equal(hasOwnServices(instance({ ports: [{ kind: "service", port: 1, shared: { host: "x" } }] })), false);
});

test("should not offer Tout arrêter without own services", () => {
  const ids = menuEntriesOf(withState("running", { services: [] }), null).map((item) => item.id);

  assert.deepEqual(ids, ["start", "restart", "stop"]);
});

test("should offer Tout arrêter with own services", () => {
  const ids = menuEntriesOf(withState("running", { services: [{ name: "db" }] }), null).map((item) => item.id);

  assert.deepEqual(ids, ["start", "restart", "stop", "stop-all"]);
});

test("should enable the entries that fit the state of the app", () => {
  const enabled = (state) =>
    menuEntriesOf(withState(state), null)
      .filter((item) => item.isEnabled)
      .map((item) => item.id);

  assert.deepEqual(enabled("running"), ["restart", "stop"]);
  assert.deepEqual(enabled("stopped"), ["start", "restart"]);
  assert.deepEqual(enabled("failed"), ["start", "restart", "stop"]);
  assert.deepEqual(enabled("starting"), ["stop"]);
});

test("should disable every entry while an action runs or the interface is offline", () => {
  for (const blockedBy of ["busy", "offline"]) {
    const items = menuEntriesOf(withState("running", { services: [{ name: "db" }] }), blockedBy);

    assert.equal(items.every((item) => !item.isEnabled), true, blockedBy);
  }
});

test("should only say that devslot does not manage an app started outside devslot", () => {
  const foreign = withState("stopped", { other_listeners: [{ port: 20100, pid: 42, comm: "node" }] });

  const items = menuEntriesOf(foreign, null);

  assert.equal(items.length, 1);
  assert.match(items[0].label, /hors devslot/);
});

test("should name the processes and the sessions in the description of Tout arrêter", () => {
  const text = stopAllDescription(
    withState("running", {
      services: [{ name: "db" }, { name: "cache" }],
      other_listeners: [{ port: 20100, pid: 4242, comm: "node" }],
      sessions: [{ id: "s1", title: "Refonte" }],
    }),
  );

  assert.match(text, /db, cache/);
  assert.match(text, /4242 node \(port 20100\)/);
  assert.match(text, /Les sessions ouvertes ne sont pas arrêtées : Refonte/);
});

test("should build the route of every action from the validated name", () => {
  assert.equal(actionPath("app-feature", "stop"), "/api/instances/app-feature/stop");
  assert.equal(actionPath("app-feature", "stop-all"), "/api/instances/app-feature/stop-all");
});

test("should be blocked while an action is pending, listed by the server, or offline", () => {
  const free = { isOffline: false, isPending: false, runningActions: [] };

  assert.equal(blockedByOf("a", free), null);
  assert.equal(blockedByOf("a", { ...free, isPending: true }), "busy");
  assert.equal(blockedByOf("a", { ...free, runningActions: [{ instance: "a", action: "start" }] }), "busy");
  assert.equal(blockedByOf("a", { ...free, runningActions: [{ instance: "b", action: "start" }] }), null);
  assert.equal(blockedByOf("a", { ...free, isOffline: true }), "offline");
});

test("should announce the result of a successful action", () => {
  const outcome = outcomeOf("stop", "app-feature", 200, { ok: true, output: "" });

  assert.deepEqual(outcome, { kind: "success", message: "app de app-feature arrêtée", output: "" });
});

test("should treat a lost answer as an unknown result, never as a failure", () => {
  const outcome = outcomeOf("start", "app-feature", 0, null);

  assert.equal(outcome.kind, "unknown");
  assert.match(outcome.message, /résultat inconnu/i);
});

test("should word a busy instance as a refusal to start a second action", () => {
  const outcome = outcomeOf("start", "app-feature", 409, { ok: false, error: "instance_busy", output: "" });

  assert.equal(outcome.kind, "busy");
  assert.equal(outcome.message, "Une action est déjà en cours sur app-feature");
});

test("should keep the last log lines of an app that failed to start", () => {
  const outcome = outcomeOf("start", "app-feature", 502, { ok: false, error: "app_failed", output: "boom\nline2" });

  assert.equal(outcome.kind, "failure");
  assert.equal(outcome.output, "boom\nline2");
});

test("should send the action as a POST with the interface header and report a lost connection", async () => {
  const calls = [];
  const lost = async (...args) => {
    calls.push(args);
    throw new Error("network down");
  };

  const outcome = await postAction(lost, "app-feature", "start");

  assert.equal(calls[0][0], "/api/instances/app-feature/start");
  assert.equal(calls[0][1].method, "POST");
  assert.equal(calls[0][1].headers["X-Devslot-UI"], "1");
  assert.equal(outcome.kind, "unknown");
});
