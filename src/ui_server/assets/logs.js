import { isOutOfDevslot } from "./actions.js";
import { element, formatClock } from "./view.js";

export const LOG_TIMEOUT_MS = 35 * 1000;

const LOG_TITLE_ID = "log-title";
const EMPTY_NOTE = "Aucune sortie gardée pour cette app";
const OUT_OF_DEVSLOT_NOTE = "devslot n'a pas son journal";
const FULL_OUTPUT_NOTE = "La sortie complète : ds logs dans le worktree";
const LOADING_NOTE = "Lecture du journal…";

/** What the journal section of an instance shows: "none", "out_of_devslot" or "readable". */
export function logAvailabilityOf(instance) {
  if (instance.app === undefined) {
    return "none";
  }
  return isOutOfDevslot(instance) ? "out_of_devslot" : "readable";
}

export function logsPath(instanceName) {
  return `/api/instances/${encodeURIComponent(instanceName)}/logs`;
}

/** The text "Copier" puts in the clipboard: the cleaned lines, joined by line breaks. */
export function logTextOf(lines) {
  return lines.join("\n");
}

function failureMessage(instanceName, error) {
  switch (error) {
    case "outdated":
      return "devslot a été mis à jour : ds ui stop && ds ui start";
    case "unknown_instance":
      return `${instanceName} n'existe plus`;
    case "busy":
      return "Le serveur est occupé : réessayez avec « Relire »";
    default:
      return "Le journal n'a pas pu être lu : réessayez avec « Relire »";
  }
}

/**
 * What an answer to a read of the journal means: { kind: "ready", lines } or
 * { kind: "error", message }. A lost connection is an error, never an empty journal.
 */
export function logOutcomeOf(instanceName, status, body) {
  const isLines = Array.isArray(body?.result?.lines) && body.result.lines.every((line) => typeof line === "string");
  if (status === 200 && body?.ok === true && isLines) {
    return { kind: "ready", lines: body.result.lines };
  }
  const error = status === 429 ? "busy" : body?.error;
  return { kind: "error", message: failureMessage(instanceName, error) };
}

export async function readLogs(fetchImpl, instanceName) {
  try {
    const response = await fetchImpl(logsPath(instanceName), {
      headers: { "X-Devslot-UI": "1" },
      cache: "no-store",
      signal: AbortSignal.timeout(LOG_TIMEOUT_MS),
    });
    const body = await response.json().catch(() => null);
    return logOutcomeOf(instanceName, response.status, body);
  } catch {
    return logOutcomeOf(instanceName, 0, null);
  }
}

function headingNode(log, handlers) {
  const reread = element("button", { className: "small-button", text: "Relire", attributes: { type: "button" } });
  reread.addEventListener("click", handlers.onReread);
  const nodes = [element("h3", { text: "Journal de l'app", attributes: { id: LOG_TITLE_ID } }), reread];
  if (log.status === "ready" && log.lines.length > 0) {
    const copy = element("button", { className: "small-button", text: "Copier", attributes: { type: "button" } });
    copy.addEventListener("click", () => handlers.onCopy(logTextOf(log.lines)));
    nodes.push(copy);
  }
  return element("div", { className: "log-head" }, nodes);
}

function readTimeNode(log) {
  const clock = formatClock(log.readAt);
  return clock === "" ? null : element("p", { className: "meta" }, [`Lu à `, element("time", { text: clock, attributes: { datetime: log.readAt } })]);
}

function bodyNode(instance, log) {
  if (log.status === "loading") {
    return element("p", { className: "meta", text: LOADING_NOTE });
  }
  if (log.status === "error") {
    return element("p", { className: "log-error", text: log.message });
  }
  if (log.lines.length === 0) {
    return element("p", { className: "meta", text: EMPTY_NOTE });
  }
  return element("pre", {
    className: "log-text",
    text: logTextOf(log.lines),
    attributes: { tabindex: "0", role: "region", "aria-label": `Journal de ${instance.name}`, "data-log-region": "" },
  });
}

/** The journal section of the panel, or null when the instance has no app. */
export function renderLog(instance, log, handlers) {
  const availability = logAvailabilityOf(instance);
  if (availability === "none") {
    return null;
  }
  if (availability === "out_of_devslot") {
    return element("section", { className: "log", attributes: { "aria-labelledby": LOG_TITLE_ID } }, [
      element("h3", { text: "Journal de l'app", attributes: { id: LOG_TITLE_ID } }),
      element("p", { className: "meta", text: OUT_OF_DEVSLOT_NOTE }),
    ]);
  }
  const nodes = [headingNode(log, handlers), readTimeNode(log), bodyNode(instance, log)];
  if (log.status === "ready") {
    nodes.push(element("p", { className: "meta", text: FULL_OUTPUT_NOTE }));
  }
  return element("section", { className: "log", attributes: { "aria-labelledby": LOG_TITLE_ID } }, nodes);
}
