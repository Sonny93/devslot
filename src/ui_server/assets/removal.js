import { UNKNOWN_TEXT, element } from "./view.js";

/** The server stops a preview after 100 s: the page waits a little longer. */
export const PREVIEW_TIMEOUT_MS = 105 * 1000;
/** The server stops a removal after 10 min and waits a minute more for its scope. */
export const REMOVE_TIMEOUT_MS = 12 * 60 * 1000;

const DIGEST_PATTERN = /^[0-9a-f]{16}$/;
const SAFE_SHELL_WORD = /^[A-Za-z0-9_./:@%+=,-]+$/;
const UNKNOWN_CODE_PREFIX = "autre raison";
const OFFLINE_NOTE = "L'interface ne répond plus : la suppression est impossible pour l'instant.";
const BUSY_NOTE = "Une action est déjà en cours sur cette instance : attendez sa fin.";
const BLOCK_NOTES = { offline: OFFLINE_NOTE, busy: BUSY_NOTE };
const CONFIRM_NOTE_ID = "removal-confirm-note";
const LOADING_NOTE = "Lecture de l'aperçu… Cela peut durer plus d'une minute si git est lent.";
const REFUSED_NOTE = "devslot refuserait cette suppression. Régler la cause dans le worktree, puis revenir.";
export const CHANGED_MESSAGE = "Le worktree a changé depuis l'aperçu : rien n'a été supprimé.";
const UNKNOWN_RESULT_NOTE =
  "Le résultat est inconnu : la suppression continue peut-être. Fermez cette fenêtre et regardez la liste après sa relecture.";

function plural(count, one, many) {
  return `${count} ${count > 1 ? many : one}`;
}

function processText(process) {
  return `${process?.comm ?? UNKNOWN_TEXT} (pid ${process?.pid ?? UNKNOWN_TEXT})`;
}

const BLOCKER_TEXTS = {
  unexamined: () => "devslot n'a pas pu tout vérifier : rien ne prouve que ce worktree ne contient pas de travail à perdre.",
  uncommitted_changes: (blocker) =>
    `${plural(blocker.count ?? 0, "modification non commitée", "modifications non commitées")}.`,
  unreachable_commits: (blocker) =>
    `${plural(blocker.count ?? 0, "commit introuvable ailleurs", "commits introuvables ailleurs")} : ${
      (blocker.count ?? 0) > 1 ? "ils seraient perdus" : "il serait perdu"
    }.`,
  session: (blocker) => `Une session Claude Code l'utilise : ${blocker.title ?? blocker.id ?? UNKNOWN_TEXT}.`,
  process: (blocker) => `Un processus y tourne : ${processText(blocker)}.`,
  locked: () => "Le worktree est verrouillé : git worktree unlock d'abord, dans un terminal.",
  main_checkout: () => "C'est le checkout principal : il ne se supprime pas.",
  changed: () => "Le worktree a changé depuis l'aperçu.",
  busy: () => "Une autre création ou suppression de ce worktree est en cours.",
  git_failed: () => "git n'a pas pu examiner le worktree.",
  app_not_stopped: () => "L'app de l'instance n'a pas pu être arrêtée.",
};

const KEPT_TEXTS = {
  unsaved_work: "il contenait du travail non enregistré",
  uncommitted_changes: "il avait des modifications non commitées",
  unreachable_commits: "il avait des commits introuvables ailleurs",
  session: "une session l'utilisait",
  process: "un processus y tournait",
  locked: "il était verrouillé",
  main_checkout: "c'est le checkout principal",
  unexamined: "devslot n'avait pas pu tout vérifier",
  changed: "il avait changé pendant la suppression",
  busy: "une autre suppression était en cours",
  git_failed: "git n'avait pas pu l'examiner",
  app_not_stopped: "son app ne s'était pas arrêtée",
};

/** One French sentence for a blocker or a refusal code; a code this page does not know is named. */
export function blockerSentence(blocker) {
  const code = String(blocker?.code ?? UNKNOWN_TEXT);
  const text = Object.hasOwn(BLOCKER_TEXTS, code) ? BLOCKER_TEXTS[code] : null;
  return text === null ? `${UNKNOWN_CODE_PREFIX} (${code}).` : text(blocker);
}

function keptSentence(kept) {
  const code = String(kept?.code ?? UNKNOWN_TEXT);
  const reason = Object.hasOwn(KEPT_TEXTS, code) ? KEPT_TEXTS[code] : `${UNKNOWN_CODE_PREFIX} (${code})`;
  return `Gardé par devslot le ${kept?.date ?? UNKNOWN_TEXT} : ${reason}.`;
}

/** The blockers in the order to read them: `unexamined` first, the others as given. */
export function sortedBlockers(blockers) {
  const list = Array.isArray(blockers) ? blockers.filter((blocker) => blocker !== null && typeof blocker === "object") : [];
  return [...list.filter((blocker) => blocker.code === "unexamined"), ...list.filter((blocker) => blocker.code !== "unexamined")];
}

export function canRemove(preview) {
  return (
    preview?.removable === true &&
    Array.isArray(preview.blockers) &&
    preview.blockers.length === 0 &&
    DIGEST_PATTERN.test(String(preview.digest ?? ""))
  );
}

export function branchSentence(branch) {
  if (branch === null || branch === undefined) {
    return "Tête détachée : aucune branche.";
  }
  const fate = branch.will_be_deleted === true ? "sera supprimée avec le worktree" : "sera gardée (non fusionnée, ou nom différent du dossier)";
  return `Branche ${branch.name ?? UNKNOWN_TEXT} : ${fate}.`;
}

/** The line just above the button: what goes away besides the folder, or null when nothing. */
export function summaryLineOf(preview) {
  const parts = [];
  if (preview.branch?.will_be_deleted === true) {
    parts.push(`branche ${preview.branch.name ?? UNKNOWN_TEXT}`);
  }
  const databases = Array.isArray(preview.shared_databases) ? preview.shared_databases.length : 0;
  if (databases > 0) {
    parts.push(plural(databases, "base partagée", "bases partagées"));
  }
  if (preview.deletes_ignored_files === true) {
    parts.push("les fichiers ignorés (.env, bases locales)");
  }
  return parts.length === 0 ? null : `Seront aussi supprimés : ${parts.join(", ")}.`;
}

/** The path as a shell word, so the terminal command shown can be pasted. */
export function shellWord(text) {
  return SAFE_SHELL_WORD.test(text) ? text : `'${text.replaceAll("'", "'\\''")}'`;
}

export function terminalCommandOf(preview) {
  return `ds worktree rm ${shellWord(String(preview.path ?? ""))}`;
}

export function previewPath(instanceName) {
  return `/api/instances/${encodeURIComponent(instanceName)}/removal`;
}

export function removePath(instanceName, digest) {
  return `/api/instances/${encodeURIComponent(instanceName)}/remove/${digest}`;
}

function errorMessage(instanceName, error) {
  switch (error) {
    case "outdated":
      return "devslot a été mis à jour : ds ui stop && ds ui start";
    case "unknown_instance":
      return `${instanceName} n'existe plus`;
    case "busy":
      return "Le serveur est occupé : réessayez dans un instant";
    case "no_systemd":
      return `systemd est injoignable : rien n'a été supprimé de ${instanceName}`;
    default:
      return null;
  }
}

function isPreview(result) {
  return result !== null && typeof result === "object" && typeof result.removable === "boolean" && Array.isArray(result.blockers);
}

/** What an answer to the preview means: { kind: "ready", preview } or { kind: "error", message, output }. */
export function previewOutcomeOf(instanceName, status, body) {
  if (status === 200 && body?.ok === true && isPreview(body.result)) {
    return { kind: "ready", preview: { ...body.result, blockers: sortedBlockers(body.result.blockers) } };
  }
  const known = errorMessage(instanceName, status === 429 ? "busy" : body?.error);
  return {
    kind: "error",
    message: known ?? "L'aperçu n'a pas pu être lu : devslot ne peut pas dire ce qui serait perdu",
    output: typeof body?.output === "string" ? body.output : "",
  };
}

function warningsOf(result) {
  return Array.isArray(result?.warnings) ? result.warnings.filter((warning) => typeof warning === "string") : [];
}

/**
 * What an answer to the removal means: "removed", "changed" (a new preview is
 * due), "refused" (blockers), "busy", "failed" or "unknown" (no usable answer:
 * the removal goes on in its own scope).
 */
export function removeOutcomeOf(instanceName, status, body) {
  if (body === null || typeof body !== "object") {
    return { kind: "unknown", message: `Résultat inconnu pour ${instanceName} : relecture en cours`, output: "" };
  }
  const result = body.result;
  const output = typeof body.output === "string" ? body.output : "";
  if (status === 200 && body.ok === true && result?.outcome === "removed") {
    const branch = result.branch === "deleted" ? "branche supprimée" : "branche gardée";
    return { kind: "removed", message: `${instanceName} supprimé, ${branch}`, output: warningsOf(result).join("\n") };
  }
  if (status === 409 && body.error === "instance_busy") {
    return { kind: "busy", message: `Une action est déjà en cours sur ${instanceName}`, output: "" };
  }
  if (result?.outcome === "refused") {
    return refusal(result, output);
  }
  const message = errorMessage(instanceName, status === 429 ? "busy" : body.error);
  return {
    kind: "failed",
    message: message ?? (typeof result?.message === "string" ? result.message : `La suppression de ${instanceName} a échoué`),
    output,
  };
}

function refusal(result, output) {
  if (result.code === "changed") {
    return { kind: "changed", message: CHANGED_MESSAGE, output: "" };
  }
  const blockers = sortedBlockers(result.blockers);
  return {
    kind: "refused",
    blockers: blockers.length > 0 ? blockers : [{ code: result.code }],
    message: "devslot a refusé la suppression : rien n'a été supprimé.",
    output,
  };
}

async function fetchJson(fetchImpl, path, options) {
  try {
    const response = await fetchImpl(path, { cache: "no-store", ...options });
    const body = await response.json().catch(() => null);
    return { status: response.status, body };
  } catch {
    return { status: 0, body: null };
  }
}

export async function readRemoval(fetchImpl, instanceName) {
  const answer = await fetchJson(fetchImpl, previewPath(instanceName), {
    headers: { "X-Devslot-UI": "1" },
    signal: AbortSignal.timeout(PREVIEW_TIMEOUT_MS),
  });
  return previewOutcomeOf(instanceName, answer.status, answer.body);
}

/** Sends the removal of the previewed worktree, with the digest of that preview. */
export async function postRemoval(fetchImpl, instanceName, preview) {
  if (!canRemove(preview)) {
    return { kind: "failed", message: "La suppression n'a pas été envoyée : l'aperçu ne l'autorise pas", output: "" };
  }
  const answer = await fetchJson(fetchImpl, removePath(instanceName, preview.digest), {
    method: "POST",
    headers: { "X-Devslot-UI": "1" },
    signal: AbortSignal.timeout(REMOVE_TIMEOUT_MS),
  });
  return removeOutcomeOf(instanceName, answer.status, answer.body);
}

/** Why the removal of the open window cannot go on: null, "busy" or "offline". */
export function removalBlockOf(instanceName, { isOffline, runningActions }) {
  if (isOffline) {
    return "offline";
  }
  return (runningActions ?? []).some((action) => action.instance === instanceName) ? "busy" : null;
}

/**
 * The buttons beside "Annuler": a danger button only for a preview without
 * blocker, disabled while a request or another action runs or the page is offline.
 */
export function removalButtonsOf(removal, blockedBy) {
  if (removal.stage === "error") {
    return [{ id: "reread", label: "Relire l'aperçu", ariaLabel: "Relire l'aperçu", isEnabled: true, note: null }];
  }
  const isReady = removal.stage === "ready" || removal.stage === "removing";
  if (!isReady || !canRemove(removal.preview)) {
    return [];
  }
  const isFree = removal.stage === "ready" && blockedBy === null;
  const note = removal.stage !== "ready" ? null : BLOCK_NOTES[blockedBy] ?? null;
  const isRemoving = removal.stage === "removing";
  const label = isRemoving ? "Suppression…" : "Supprimer";
  const ariaLabel = isRemoving ? `Suppression de ${removal.name} en cours` : `Supprimer ${removal.name}`;
  return [{ id: "confirm", label, ariaLabel, isEnabled: isFree, note }];
}

/** The label of the cancel button: "Annuler" before the request leaves, else "Fermer" (the request goes on). */
export function cancelLabelOf(removal) {
  const isCancellable = removal.stage === "ready" && canRemove(removal.preview);
  return isCancellable ? "Annuler" : "Fermer";
}

/** What the live region of the window says when the stage changes. */
export function removalStatusOf(removal, blockedBy = null) {
  switch (removal.stage) {
    case "loading":
      return `Lecture de l'aperçu de ${removal.name}`;
    case "ready":
      return readyStatusOf(removal, blockedBy);
    case "removing":
      return `Suppression de ${removal.name} en cours`;
    default:
      return removal.message ?? "";
  }
}

function readyStatusOf(removal, blockedBy) {
  const verdict = canRemove(removal.preview)
    ? `Aperçu de ${removal.name} : la suppression est possible`
    : `Aperçu de ${removal.name} : devslot refuserait cette suppression`;
  const blockNote = canRemove(removal.preview) ? BLOCK_NOTES[blockedBy] ?? "" : "";
  const sentences = [removal.notice, `${verdict}.`, blockNote];
  return sentences.filter((part) => typeof part === "string" && part !== "").join(" ");
}

function processList(title, processes) {
  const list = Array.isArray(processes) ? processes : [];
  if (list.length === 0) {
    return null;
  }
  return element("div", {}, [
    element("h3", { text: title }),
    element("ul", { className: "plain-list" }, list.map((process) => element("li", { text: processText(process) }))),
  ]);
}

function blockersNode(blockers, preview) {
  return element("div", { className: "removal-blockers" }, [
    element("p", { className: "log-error", text: REFUSED_NOTE }),
    element("ul", { className: "plain-list" }, blockers.map((blocker) => element("li", { text: blockerSentence(blocker) }))),
    preview === null
      ? null
      : element("p", {}, ["Le même aperçu dans un terminal : ", element("code", { text: terminalCommandOf(preview) })]),
  ]);
}

function previewNodes(removal) {
  const { preview } = removal;
  const facts = element("dl", { className: "facts" }, [
    element("dt", { text: "Chemin" }),
    element("dd", {}, [element("code", { text: String(preview.path ?? UNKNOWN_TEXT) })]),
    element("dt", { text: "Branche" }),
    element("dd", { text: branchSentence(preview.branch) }),
  ]);
  const preface = removal.notice ? element("p", { className: "row-note", text: removal.notice }) : null;
  if (!canRemove(preview)) {
    return [preface, facts, blockersNode(preview.blockers, preview), ...detailNodes(preview)];
  }
  return [preface, facts, ...detailNodes(preview), summaryNode(preview)];
}

function detailNodes(preview) {
  return [
    processList("Processus arrêtés par la suppression", preview.will_stop),
    processList("Processus laissés en marche", preview.left_running),
    preview.kept ? element("p", { className: "meta", text: keptSentence(preview.kept) }) : null,
  ];
}

function summaryNode(preview) {
  const line = summaryLineOf(preview);
  return line === null ? null : element("p", { className: "removal-summary", text: line });
}

/** The content of the window body for a stage, as DOM nodes. */
export function removalBodyOf(removal) {
  switch (removal.stage) {
    case "loading":
      return [element("p", { className: "meta", text: LOADING_NOTE })];
    case "ready":
    case "removing":
      return previewNodes(removal).filter(Boolean);
    case "refused":
      return [element("p", { className: "log-error", text: removal.message }), blockersNode(removal.blockers, null)];
    case "unknown":
      return [element("p", { className: "log-error", text: UNKNOWN_RESULT_NOTE })];
    default:
      return [
        element("p", { className: "log-error", text: removal.message }),
        removal.output ? element("pre", { className: "banner-output", text: removal.output }) : null,
      ].filter(Boolean);
  }
}

/** The buttons beside "Annuler", as DOM nodes; `handlers` has `onConfirm` and `onReread`. */
export function removalButtonNodesOf(removal, blockedBy, handlers) {
  return removalButtonsOf(removal, blockedBy).flatMap((button) => {
    const node = element("button", {
      className: button.id === "confirm" ? "button button-danger" : "button",
      text: button.label,
      attributes: {
        type: "button",
        "aria-disabled": String(!button.isEnabled),
        "aria-label": button.ariaLabel,
        "data-removal-button": button.id,
        ...(button.note ? { "aria-describedby": CONFIRM_NOTE_ID } : {}),
      },
    });
    node.addEventListener("click", () => {
      if (node.getAttribute("aria-disabled") !== "true") {
        (button.id === "confirm" ? handlers.onConfirm : handlers.onReread)();
      }
    });
    const note = button.note ? element("p", { className: "meta", text: button.note, attributes: { id: CONFIRM_NOTE_ID } }) : null;
    return [note, node].filter(Boolean);
  });
}
