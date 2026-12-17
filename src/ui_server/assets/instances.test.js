import assert from "node:assert/strict";
import { test } from "node:test";

import {
  appStatus,
  groupByProject,
  isInactive,
  keptNoteOf,
  matchesFilter,
  matchesSearch,
  servicesOf,
  visibleInstances,
} from "./instances.js";

const READ_AT = "2026-12-17T12:00:00Z";
const DAY_MS = 24 * 60 * 60 * 1000;

function daysBefore(days) {
  return new Date(Date.parse(READ_AT) - days * DAY_MS).toISOString();
}

function worktree(overrides = {}) {
  return {
    name: "app-feature",
    project: "app",
    worktree: true,
    branch: "feat/search",
    sessions: [],
    other_listeners: [],
    ports: [{ var: "PORT", port: 20100, kind: "web", url: "http://localhost:20100" }],
    last_activity: daysBefore(8),
    app: { state: "stopped", since: null },
    ...overrides,
  };
}

test("should be inactive when a linked worktree has been idle for 8 days", () => {
  assert.equal(isInactive(worktree(), READ_AT), true);
});

test("should not be inactive when the worktree has been idle for 6 days", () => {
  assert.equal(isInactive(worktree({ last_activity: daysBefore(6) }), READ_AT), false);
});

test("should never call the main checkout inactive", () => {
  assert.equal(isInactive(worktree({ worktree: false }), READ_AT), false);
});

test("should not be inactive when a session is present", () => {
  const sessions = [{ id: "a", title: null }];
  assert.equal(isInactive(worktree({ sessions }), READ_AT), false);
});

test("should not be inactive when the last activity is unknown", () => {
  assert.equal(isInactive(worktree({ last_activity: null }), READ_AT), false);
});

test("should not be inactive when the app runs", () => {
  const app = { state: "running", since: daysBefore(9) };
  assert.equal(isInactive(worktree({ app }), READ_AT), false);
});

test("should not be inactive when a program outside devslot holds the web port", () => {
  const other_listeners = [{ port: 20100, pid: 7, comm: "vite" }];
  assert.equal(isInactive(worktree({ other_listeners }), READ_AT), false);
});

test("should keep running, starting, stopping and outside-devslot instances in the running filter", () => {
  const states = ["running", "starting", "stopping"];
  for (const state of states) {
    assert.equal(matchesFilter(worktree({ app: { state } }), "running", READ_AT), true, state);
  }
  const foreign = worktree({ other_listeners: [{ port: 20100, pid: 7, comm: "vite" }] });
  assert.equal(matchesFilter(foreign, "running", READ_AT), true);
  assert.equal(matchesFilter(worktree({ app: { state: "failed" } }), "running", READ_AT), false);
  assert.equal(matchesFilter(worktree({ app: undefined }), "running", READ_AT), false);
});

test("should find an instance by project, name, branch or description without accents or case", () => {
  const instance = worktree({ description: "Refonte de l'écran Équipes" });
  assert.equal(matchesSearch(instance, "APP"), true);
  assert.equal(matchesSearch(instance, "feature"), true);
  assert.equal(matchesSearch(instance, "FEAT/sea"), true);
  assert.equal(matchesSearch(instance, "equipes"), true);
  assert.equal(matchesSearch(instance, "écran"), true);
  assert.equal(matchesSearch(instance, "nothing"), false);
});

test("should combine the project, the filter and the search", () => {
  const instances = [worktree(), worktree({ name: "other", project: "tool" })];
  const shown = visibleInstances(instances, { filterId: "inactive", query: "", project: "tool" }, READ_AT);
  assert.deepEqual(shown.map((instance) => instance.name), ["other"]);
});

test("should group instances by project name, instances without one last under a placeholder", () => {
  const groups = groupByProject([worktree({ project: null }), worktree({ project: "zed" }), worktree()]);
  assert.deepEqual(groups.map((group) => group.name), ["(sans projet)", "app", "zed"]);
});

test("should name each known app state with a word", () => {
  const labels = ["running", "starting", "stopping", "stopped"].map(
    (state) => appStatus(worktree({ app: { state, since: null } }), READ_AT).label,
  );
  assert.deepEqual(labels, ["En marche", "Démarrage", "Arrêt", "Arrêtée"]);
});

test("should give the reason of a failure", () => {
  const app = { state: "failed", since: null, failure: "exit-code", exit_status: 3 };
  const status = appStatus(worktree({ app }), READ_AT);
  assert.equal(status.label, "Échec");
  assert.equal(status.detail, "code de sortie 3");
});

test("should show unknown for a state or a failure this page does not know", () => {
  assert.equal(appStatus(worktree({ app: { state: "frozen" } }), READ_AT).label, "inconnu");
  const failed = appStatus(worktree({ app: { state: "failed", failure: "melted" } }), READ_AT);
  assert.equal(failed.detail, "cause inconnu");
});

test("should say the state is unknown when systemd did not answer and that there is no app when the key is absent", () => {
  assert.match(appStatus(worktree({ app: null }), READ_AT).label, /systemd n'a pas répondu/);
  assert.equal(appStatus(worktree({ app: undefined }), READ_AT).label, "Pas d'app");
});

test("should say outside devslot when another process holds the web port of a stopped app", () => {
  const other_listeners = [{ port: 20100, pid: 42, comm: "vite" }];
  const status = appStatus(worktree({ other_listeners }), READ_AT);
  assert.equal(status.label, "Hors devslot");
  assert.equal(status.detail, "vite (pid 42)");
});

test("should compute the duration against the read time of the server, not the browser clock", () => {
  const since = new Date(Date.parse(READ_AT) - 2 * 60 * 60 * 1000).toISOString();
  const status = appStatus(worktree({ app: { state: "running", since } }), READ_AT);
  assert.equal(status.detail, "depuis 2 h");
});

test("should note a kept worktree only for a known instance", () => {
  const kept = [
    { instance: "app-feature", date: "2026-12-10", reason: "uncommitted changes" },
    { instance: null, date: "2026-12-11", reason: "locked" },
  ];
  assert.equal(
    keptNoteOf(worktree(), kept),
    "Gardé par devslot le 2026-12-10 : uncommitted changes",
  );
  assert.equal(keptNoteOf(worktree({ name: "none" }), kept), null);
});

test("should join own services and shared services of the ports", () => {
  const instance = worktree({
    services: [{ name: "redis", running: true }],
    ports: [{ var: "DB_PORT", port: 5432, kind: "service", service: "postgres", shared: true }],
  });
  const { own, shared } = servicesOf(instance);
  assert.deepEqual(own.map((service) => service.name), ["redis"]);
  assert.deepEqual(shared, [{ name: "postgres", port: 5432 }]);
});
