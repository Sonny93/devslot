import assert from "node:assert/strict";
import { test } from "node:test";

import { ACTION_TIMEOUT_MS, menuEntriesOf } from "./actions.js";
import {
  PREVIEW_TIMEOUT_MS,
  REMOVE_TIMEOUT_MS,
  blockerSentence,
  branchSentence,
  canRemove,
  cancelLabelOf,
  postRemoval,
  previewOutcomeOf,
  removalBlockOf,
  removalButtonsOf,
  removalStatusOf,
  removeOutcomeOf,
  removePath,
  shellWord,
  sortedBlockers,
  summaryLineOf,
  terminalCommandOf,
} from "./removal.js";

const DIGEST = "9f2c4a1b7e3d0c55";

function preview(overrides = {}) {
  return {
    version: 1,
    path: "/home/me/dev/.worktrees/app/feat",
    instance: "app-feat-3f2a",
    branch: { name: "feat", will_be_deleted: true },
    removable: true,
    blockers: [],
    digest: DIGEST,
    will_stop: [{ pid: 4100, comm: "node" }],
    left_running: [],
    deletes_ignored_files: true,
    shared_databases: [],
    kept: null,
    ...overrides,
  };
}

function removal(stage, overrides = {}) {
  return { name: "app-feat-3f2a", stamp: 1, stage, preview: preview(), notice: "", message: "", output: "", blockers: [], ...overrides };
}

function refusedPreview() {
  return preview({ removable: false, blockers: [{ code: "uncommitted_changes", count: 2 }] });
}

function recordingFetch(status, body) {
  const calls = [];
  const fetchImpl = async (path, options) => {
    calls.push({ path, options });
    return { status, json: async () => body };
  };
  return { fetchImpl, calls };
}

test("should give each blocker code its own French sentence", () => {
  const blockers = [
    { code: "unexamined" },
    { code: "uncommitted_changes", count: 3 },
    { code: "unreachable_commits", count: 1 },
    { code: "session", id: "0b6c1a52", title: "Refonte de l'auth" },
    { code: "process", pid: 4242, comm: "nvim" },
    { code: "locked" },
    { code: "main_checkout" },
    { code: "changed" },
    { code: "busy" },
    { code: "git_failed" },
    { code: "app_not_stopped" },
  ];

  const sentences = blockers.map(blockerSentence);

  assert.equal(new Set(sentences).size, blockers.length);
  assert.match(sentences[0], /devslot n'a pas pu tout vérifier/);
  assert.match(sentences[1], /^3 modifications non commitées/);
  assert.match(sentences[2], /^1 commit introuvable ailleurs/);
  assert.match(sentences[3], /Refonte de l'auth/);
  assert.match(sentences[4], /nvim \(pid 4242\)/);
  for (const sentence of sentences) {
    assert.doesNotMatch(sentence, /autre raison/);
  }
});

test("should name a code it does not know", () => {
  assert.equal(blockerSentence({ code: "brand_new" }), "autre raison (brand_new).");
  assert.equal(blockerSentence({}), "autre raison (inconnu).");
});

test("should name a session without a title by its id", () => {
  assert.match(blockerSentence({ code: "session", id: "0b6c1a52", title: null }), /0b6c1a52/);
});

test("should put unexamined first and keep the order of the others", () => {
  const sorted = sortedBlockers([{ code: "locked" }, { code: "uncommitted_changes", count: 1 }, { code: "unexamined" }]);

  assert.deepEqual(
    sorted.map((blocker) => blocker.code),
    ["unexamined", "locked", "uncommitted_changes"],
  );
});

test("should sum up what goes besides the folder: branch, shared databases, ignored files", () => {
  const line = summaryLineOf(preview({ shared_databases: [{ server: "s", database: "a" }, { server: "s", database: "b" }] }));

  assert.equal(line, "Seront aussi supprimés : branche feat, 2 bases partagées, les fichiers ignorés (.env, bases locales).");
});

test("should leave a kept branch out of the summary and say nothing when nothing else goes", () => {
  const kept = preview({ branch: { name: "feat", will_be_deleted: false }, deletes_ignored_files: false });
  const databaseOnly = preview({ branch: null, deletes_ignored_files: false, shared_databases: [{}] });

  assert.equal(summaryLineOf(kept), null);
  assert.equal(summaryLineOf(databaseOnly), "Seront aussi supprimés : 1 base partagée.");
});

test("should say what happens to the branch", () => {
  assert.match(branchSentence({ name: "feat", will_be_deleted: true }), /supprimée/);
  assert.match(branchSentence({ name: "feat", will_be_deleted: false }), /gardée/);
  assert.match(branchSentence(null), /Tête détachée/);
});

test("should never mention force anywhere the user reads", () => {
  const codes = ["unexamined", "locked", "main_checkout", "busy", "changed", "git_failed", "app_not_stopped"];
  const texts = [
    ...codes.map((code) => blockerSentence({ code })),
    terminalCommandOf(preview()),
    summaryLineOf(preview()),
    removalStatusOf(removal("ready")),
    removalStatusOf(removal("ready", { preview: refusedPreview() })),
  ];

  for (const text of texts) {
    assert.doesNotMatch(text, /force/i);
  }
});

test("should offer no Supprimer button when devslot would refuse", () => {
  const refused = removal("ready", { preview: refusedPreview() });

  assert.deepEqual(removalButtonsOf(refused, null), []);
  assert.equal(cancelLabelOf(refused), "Fermer");
});

test("should offer no Supprimer button when the preview says removable but lists a blocker", () => {
  const contradictory = removal("ready", { preview: preview({ removable: true, blockers: [{ code: "locked" }] }) });

  assert.deepEqual(removalButtonsOf(contradictory, null), []);
});

test("should offer no Supprimer button without a valid digest", () => {
  for (const digest of [undefined, "", "../x", "0123456789abcde", "0123456789ABCDEF"]) {
    assert.equal(canRemove(preview({ digest })), false, String(digest));
  }
});

test("should name the danger button after the worktree and enable it only when free", () => {
  const [button] = removalButtonsOf(removal("ready"), null);

  assert.equal(button.label, "Supprimer");
  assert.equal(button.ariaLabel, "Supprimer app-feat-3f2a");
  assert.equal(button.isEnabled, true);
  assert.equal(cancelLabelOf(removal("ready")), "Annuler");
});

test("should disable the button during the request, when another action runs and when offline", () => {
  assert.equal(removalButtonsOf(removal("removing"), null)[0].isEnabled, false);
  assert.equal(removalButtonsOf(removal("ready"), "busy")[0].isEnabled, false);
  assert.equal(removalButtonsOf(removal("ready"), "offline")[0].isEnabled, false);
  assert.match(removalButtonsOf(removal("ready"), "offline")[0].note, /ne répond plus/);
  assert.equal(removalButtonsOf(removal("removing"), "busy")[0].note, null);
  assert.equal(cancelLabelOf(removal("removing")), "Fermer");
});

test("should name the button after the running request while the removal goes on", () => {
  const button = removalButtonsOf(removal("removing"), null)[0];

  assert.equal(button.label, "Suppression…");
  assert.equal(button.ariaLabel, "Suppression de app-feat-3f2a en cours");
});

test("should announce the changed-preview notice and why the button is disabled", () => {
  const notice = "Le worktree a changé depuis l'aperçu : rien n'a été supprimé. Voici le nouvel aperçu.";

  const changed = removalStatusOf(removal("ready", { notice }), null);
  const offline = removalStatusOf(removal("ready"), "offline");
  const busy = removalStatusOf(removal("ready"), "busy");

  assert.match(changed, /^Le worktree a changé/);
  assert.match(changed, /la suppression est possible\.$/);
  assert.match(offline, /ne répond plus/);
  assert.match(busy, /attendez sa fin/);
});

test("should block the removal when the interface is offline or another action runs on the instance", () => {
  assert.equal(removalBlockOf("a", { isOffline: true, runningActions: [] }), "offline");
  assert.equal(removalBlockOf("a", { isOffline: false, runningActions: [{ instance: "a", action: "start" }] }), "busy");
  assert.equal(removalBlockOf("a", { isOffline: false, runningActions: [{ instance: "b" }] }), null);
  assert.equal(removalBlockOf("a", { isOffline: false, runningActions: undefined }), null);
});

test("should send the digest of the displayed preview, never anything forced", async () => {
  const { fetchImpl, calls } = recordingFetch(200, { ok: true, result: { outcome: "removed", branch: "deleted", warnings: [] } });

  const outcome = await postRemoval(fetchImpl, "app-feat-3f2a", preview());

  assert.equal(calls.length, 1);
  assert.equal(calls[0].path, `/api/instances/app-feat-3f2a/remove/${DIGEST}`);
  assert.equal(calls[0].options.method, "POST");
  assert.doesNotMatch(calls[0].path, /force/);
  assert.equal(outcome.kind, "removed");
});

test("should not send anything for a preview that does not allow the removal", async () => {
  const { fetchImpl, calls } = recordingFetch(200, {});

  const outcome = await postRemoval(fetchImpl, "a", refusedPreview());

  assert.equal(calls.length, 0);
  assert.equal(outcome.kind, "failed");
});

test("should encode the name in the path", () => {
  assert.equal(removePath("a b", DIGEST), `/api/instances/a%20b/remove/${DIGEST}`);
});

test("should read a preview and sort its blockers", () => {
  const body = { ok: true, result: preview({ removable: false, blockers: [{ code: "locked" }, { code: "unexamined" }] }) };

  const outcome = previewOutcomeOf("a", 200, body);

  assert.equal(outcome.kind, "ready");
  assert.equal(outcome.preview.blockers[0].code, "unexamined");
});

test("should refuse to read an answer that is not a preview", () => {
  const answers = [
    [200, { ok: true, result: { removable: "yes" } }],
    [200, null],
    [500, { ok: false, error: "failed" }],
  ];

  for (const [status, body] of answers) {
    assert.equal(previewOutcomeOf("a", status, body).kind, "error");
  }
  assert.match(previewOutcomeOf("a", 404, { ok: false, error: "unknown_instance" }).message, /n'existe plus/);
  assert.match(previewOutcomeOf("a", 429, { error: "busy" }).message, /occupé/);
});

test("should say that a removed worktree is gone and what became of its branch", () => {
  const removed = removeOutcomeOf("a", 200, { ok: true, result: { outcome: "removed", branch: "deleted", warnings: ["x"] } });
  const kept = removeOutcomeOf("a", 200, { ok: true, result: { outcome: "removed", branch: "kept", warnings: [] } });

  assert.deepEqual(removed, { kind: "removed", message: "a supprimé, branche supprimée", output: "x" });
  assert.equal(kept.message, "a supprimé, branche gardée");
});

test("should ask for a new preview when the worktree changed since", () => {
  const outcome = removeOutcomeOf("a", 409, { ok: false, error: "refused", result: { outcome: "refused", code: "changed", blockers: [] } });

  assert.equal(outcome.kind, "changed");
  assert.match(outcome.message, /a changé depuis l'aperçu/);
});

test("should list the blockers of any other refusal", () => {
  const blockers = [{ code: "uncommitted_changes", count: 1 }];
  const body = { ok: false, error: "refused", result: { outcome: "refused", code: "uncommitted_changes", blockers } };

  const outcome = removeOutcomeOf("a", 409, body);

  assert.equal(outcome.kind, "refused");
  assert.deepEqual(outcome.blockers, blockers);
});

test("should name the code of a refusal that lists no blocker", () => {
  const body = { ok: false, error: "refused", result: { outcome: "refused", code: "busy", blockers: [] } };

  assert.deepEqual(removeOutcomeOf("a", 409, body).blockers, [{ code: "busy" }]);
});

test("should show the message and the output of a failed removal", () => {
  const body = { ok: false, error: "failed", output: "git said no", result: { outcome: "failed", message: "boom" } };

  assert.deepEqual(removeOutcomeOf("a", 500, body), { kind: "failed", message: "boom", output: "git said no" });
});

test("should treat a busy instance as busy and a lost answer as unknown, never as a failure", () => {
  assert.equal(removeOutcomeOf("a", 409, { ok: false, error: "instance_busy" }).kind, "busy");
  assert.equal(removeOutcomeOf("a", 0, null).kind, "unknown");
});

test("should quote a path with spaces or quotes so the terminal command can be pasted", () => {
  assert.equal(shellWord("/home/me/dev/a-b_c"), "/home/me/dev/a-b_c");
  assert.equal(shellWord("/home/me/my dir"), "'/home/me/my dir'");
  assert.equal(shellWord("/home/me/it's"), "'/home/me/it'\\''s'");
  assert.equal(terminalCommandOf(preview()), "ds worktree rm /home/me/dev/.worktrees/app/feat");
});

test("should wait for a preview past the 100 s of the server and for a removal past its 11 min", () => {
  assert.ok(PREVIEW_TIMEOUT_MS > 100 * 1000);
  assert.ok(REMOVE_TIMEOUT_MS > 11 * 60 * 1000);
  assert.equal(ACTION_TIMEOUT_MS, REMOVE_TIMEOUT_MS);
});

test("should offer the removal in the menu of a worktree only, off while busy or offline", () => {
  const worktree = { name: "w", worktree: true, app: { state: "running" } };
  const main = { name: "m", worktree: false, app: { state: "running" } };
  const idsOf = (entries) => entries.map((entry) => entry.id);
  const removeOf = (entries) => entries.find((entry) => entry.id === "remove");

  assert.ok(idsOf(menuEntriesOf(worktree, null)).includes("remove"));
  assert.ok(!idsOf(menuEntriesOf(main, null)).includes("remove"));
  assert.equal(removeOf(menuEntriesOf(worktree, "busy")).isEnabled, false);
  assert.equal(removeOf(menuEntriesOf(worktree, "offline")).isEnabled, false);
  assert.equal(removeOf(menuEntriesOf(worktree, null)).label, "Supprimer le worktree…");
});
