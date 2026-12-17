import { foreignListener } from "./instances.js";
import { UNKNOWN_TEXT, element, safeLink } from "./view.js";

export const ACTION_TIMEOUT_MS = 12 * 60 * 1000;

export const ACTIONS = {
  start: { route: "start", pending: "Démarrage…", menu: "Démarrer" },
  restart: { route: "restart", pending: "Redémarrage…", menu: "Redémarrer l'app" },
  stop: { route: "stop", pending: "Arrêt…", menu: "Arrêter l'app" },
  "stop-all": { route: "stop-all", pending: "Arrêt complet…", menu: "Tout arrêter" },
};

const STARTABLE_STATES = ["stopped", "failed"];
const STOPPABLE_STATES = ["running", "starting", "failed"];
const RESTARTABLE_STATES = ["running", "stopped", "failed"];
export const REMOVE_ENTRY_ID = "remove";
const REMOVE_ENTRY_LABEL = "Supprimer le worktree…";
const OUT_OF_DEVSLOT_NOTE = "Lancée hors devslot : ds ne la démarre ni ne l'arrête.";
const OFFLINE_NOTE = "L'interface ne répond plus : aucune action possible.";
const BUSY_NOTE = "Une action est déjà en cours sur cette instance.";
const OUTPUT_EMPTY_NOTE = "Aucune sortie.";

export function hasOwnServices(instance) {
  if (Array.isArray(instance.services)) {
    return instance.services.length > 0;
  }
  return (instance.ports ?? []).some((port) => port.kind === "service" && !port.shared);
}

export function isOutOfDevslot(instance) {
  const app = instance.app;
  return app != null && app.state !== "running" && foreignListener(instance) !== null;
}

/** The address "Ouvrir" goes to: the Tunneler link when the instance has one, else the app. */
export function openTargetOf(instance) {
  const tunneler = safeLink(instance.tunneler?.url, "tunneler");
  if (tunneler !== null) {
    return { href: tunneler, isTunneler: true };
  }
  const direct = directAddressOf(instance);
  return direct === null ? null : { href: direct, isTunneler: false };
}

export function directAddressOf(instance) {
  return safeLink(instance.app_url, "local");
}

/**
 * The main button of an instance: { kind: "open" | "action" | "waiting" | "none", ... }.
 */
export function primaryActionOf(instance) {
  const openTarget = openTargetOf(instance);
  const openButton = openTarget === null ? { kind: "none" } : { kind: "open", label: "Ouvrir", target: openTarget };
  if (isOutOfDevslot(instance)) {
    return openButton;
  }
  const app = instance.app;
  if (app === undefined) {
    return hasOwnServices(instance)
      ? { kind: "action", id: "start", label: "Démarrer les services" }
      : { kind: "none" };
  }
  if (app === null) {
    return { kind: "none" };
  }
  switch (app.state) {
    case "running":
      return openButton;
    case "starting":
      return { kind: "waiting", label: "Démarrage…" };
    case "stopped":
      return { kind: "action", id: "start", label: "Démarrer" };
    case "failed":
      return { kind: "action", id: "restart", label: "Redémarrer" };
    default:
      return { kind: "none" };
  }
}

function listenerLine(listener) {
  return `${listener.pid ?? UNKNOWN_TEXT} ${listener.comm ?? UNKNOWN_TEXT} (port ${listener.port ?? UNKNOWN_TEXT})`;
}

/**
 * What "Tout arrêter" (ds down) stops, in words: the app, the services of the
 * instance, and the processes of the user in its folder that listen on its
 * ports or were started by devslot. Open sessions are never stopped.
 */
export function stopAllDescription(instance) {
  const services = Array.isArray(instance.services) ? instance.services.map((service) => service.name) : [];
  const parts = [
    services.length > 0 ? `Arrête l'app et les services (${services.join(", ")}).` : "Arrête l'app et les services.",
  ];
  const listeners = instance.other_listeners ?? [];
  if (listeners.length > 0) {
    parts.push(
      `Arrête aussi, s'ils tournent dans son dossier : ${listeners.map(listenerLine).join(", ")}.`,
    );
  }
  const sessions = instance.sessions ?? [];
  if (sessions.length > 0) {
    const titles = sessions.map((session) => session.title ?? session.id ?? UNKNOWN_TEXT).join(", ");
    parts.push(`Les sessions ouvertes ne sont pas arrêtées : ${titles}.`);
  }
  return parts.join(" ");
}

function entry(id, instance, isEnabled, note = null) {
  return {
    id,
    label: ACTIONS[id].menu,
    isEnabled,
    note,
    description: id === "stop-all" ? stopAllDescription(instance) : null,
  };
}

function stateOf(instance) {
  return instance.app?.state ?? null;
}

/**
 * The entries of the menu of an instance. `blockedBy` is null, "busy" or
 * "offline": every entry that would start something is then disabled.
 */
export function menuEntriesOf(instance, blockedBy) {
  const blockNote = blockedBy === "offline" ? OFFLINE_NOTE : blockedBy === "busy" ? BUSY_NOTE : null;
  const isFree = blockedBy === null;
  const entries = [];
  if (isOutOfDevslot(instance)) {
    entries.push({ id: "note", label: OUT_OF_DEVSLOT_NOTE, isEnabled: false, isNote: true });
  } else if (instance.app === undefined) {
    entries.push({ ...entry("start", instance, isFree && hasOwnServices(instance), blockNote), label: "Démarrer les services" });
  } else {
    const state = stateOf(instance);
    entries.push(entry("start", instance, isFree && STARTABLE_STATES.includes(state), blockNote));
    entries.push(entry("restart", instance, isFree && RESTARTABLE_STATES.includes(state), blockNote));
    entries.push(entry("stop", instance, isFree && STOPPABLE_STATES.includes(state), blockNote));
  }
  if (hasOwnServices(instance)) {
    entries.push(entry("stop-all", instance, isFree, blockNote));
  }
  if (instance.worktree === true) {
    entries.push({ id: REMOVE_ENTRY_ID, label: REMOVE_ENTRY_LABEL, isEnabled: isFree, note: blockNote, description: null });
  }
  return entries;
}

export function actionPath(instanceName, actionId) {
  return `/api/instances/${encodeURIComponent(instanceName)}/${ACTIONS[actionId].route}`;
}

const SUCCESS_TEXTS = {
  start: (name) => `${name} en marche`,
  restart: (name) => `app de ${name} redémarrée`,
  stop: (name) => `app de ${name} arrêtée`,
  "stop-all": (name) => `${name} arrêtée, services compris`,
};

const FAILURE_TEXTS = {
  start: (name) => `Le démarrage de ${name} a échoué`,
  restart: (name) => `Le redémarrage de ${name} a échoué`,
  stop: (name) => `L'arrêt de l'app de ${name} a échoué`,
  "stop-all": (name) => `L'arrêt complet de ${name} a échoué`,
};

/**
 * What an answer to an action means: { kind: "success" | "failure" | "busy" | "unknown",
 * message, output }. A lost connection is "unknown", never a failure: the
 * action goes on in its own unit.
 */
export function outcomeOf(actionId, instanceName, status, body) {
  if (body === null || typeof body !== "object") {
    return {
      kind: "unknown",
      message: `Résultat inconnu pour ${instanceName} : relecture en cours`,
      output: "",
    };
  }
  const output = typeof body.output === "string" ? body.output : "";
  if (status === 200 && body.ok === true) {
    return { kind: "success", message: SUCCESS_TEXTS[actionId](instanceName), output };
  }
  if (status === 409 && body.error === "instance_busy") {
    return { kind: "busy", message: `Une action est déjà en cours sur ${instanceName}`, output: "" };
  }
  return { kind: "failure", message: failureMessage(actionId, instanceName, body.error), output };
}

function failureMessage(actionId, instanceName, error) {
  switch (error) {
    case "outdated":
      return "devslot a été mis à jour : ds ui stop && ds ui start";
    case "no_systemd":
      return `systemd est injoignable : rien n'a été fait sur ${instanceName}`;
    case "unknown_instance":
      return `${instanceName} n'existe plus`;
    case "busy":
      return "Le serveur est occupé : réessayez dans un instant";
    case "app_failed":
      return `L'app de ${instanceName} n'a pas démarré`;
    default:
      return FAILURE_TEXTS[actionId](instanceName);
  }
}

export async function postAction(fetchImpl, instanceName, actionId) {
  try {
    const response = await fetchImpl(actionPath(instanceName, actionId), {
      method: "POST",
      headers: { "X-Devslot-UI": "1" },
      cache: "no-store",
      signal: AbortSignal.timeout(ACTION_TIMEOUT_MS),
    });
    const body = await response.json().catch(() => null);
    return outcomeOf(actionId, instanceName, response.status, body);
  } catch {
    return outcomeOf(actionId, instanceName, 0, null);
  }
}

/** Why the actions of `instanceName` are off: null, "busy" or "offline". */
export function blockedByOf(instanceName, { isOffline, isPending, runningActions }) {
  if (isOffline) {
    return "offline";
  }
  const isListed = (runningActions ?? []).some((action) => action.instance === instanceName);
  return isPending || isListed ? "busy" : null;
}

export function outputNoteOf(output) {
  return output === "" ? OUTPUT_EMPTY_NOTE : output;
}

function primaryNode(instance, primary, context, region) {
  const common = { "data-primary-for": instance.name, "data-region": region };
  if (primary.kind === "open") {
    const attributes = { href: primary.target.href, ...common };
    if (!primary.target.isTunneler) {
      attributes.target = "_blank";
      attributes.rel = "noopener noreferrer";
    }
    attributes["aria-label"] = `${primary.label} ${instance.name}`;
    return element("a", { className: "button button-primary", text: primary.label, attributes });
  }
  const isWaiting = primary.kind === "waiting" || context.blockedBy !== null;
  const button = element("button", {
    className: "button button-primary",
    text: primary.label,
    attributes: {
      type: "button",
      "aria-disabled": String(isWaiting),
      "aria-label": `${primary.label} ${instance.name}`,
      ...common,
    },
  });
  if (primary.kind === "action") {
    button.addEventListener("click", () => {
      if (button.getAttribute("aria-disabled") !== "true") {
        context.onAction(instance, primary.id, region);
      }
    });
  }
  return button;
}

export function renderPrimary(instance, context, region) {
  const primary = primaryActionOf(instance);
  return primary.kind === "none" ? null : primaryNode(instance, primary, context, region);
}

function itemNode(item, instance, context) {
  if (item.isNote) {
    return element("li", { className: "menu-note", text: item.label, attributes: { role: "none" } });
  }
  const content = [element("span", { className: "menu-label", text: item.label })];
  if (item.description) {
    content.push(element("span", { className: "menu-description", text: item.description }));
  }
  if (!item.isEnabled && item.note) {
    content.push(element("span", { className: "menu-description", text: item.note }));
  }
  const button = element(
    "button",
    {
      className: "menu-item",
      attributes: { type: "button", role: "menuitem", tabindex: "-1", "aria-disabled": String(!item.isEnabled) },
    },
    content,
  );
  button.dataset.menuAction = item.id;
  if (item.id === REMOVE_ENTRY_ID) {
    button.classList.add("menu-danger");
  }
  button.addEventListener("click", () => {
    if (button.getAttribute("aria-disabled") !== "true") {
      context.onMenuAction(instance, item.id);
    }
  });
  return element("li", { attributes: { role: "none" } }, [button]);
}

function moveFocus(list, current, step) {
  const items = [...list.querySelectorAll("[role=menuitem]")];
  if (items.length === 0) {
    return;
  }
  const index = items.indexOf(current);
  const next = step === "first" ? 0 : step === "last" ? items.length - 1 : (index + step + items.length) % items.length;
  items[next].focus();
}

function handleMenuKey(event, instance, context) {
  const list = event.currentTarget;
  const keyMoves = { ArrowDown: 1, ArrowUp: -1, Home: "first", End: "last" };
  if (event.key in keyMoves) {
    event.preventDefault();
    moveFocus(list, document.activeElement, keyMoves[event.key]);
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    context.onMenuClose(instance.name, true);
    return;
  }
  if (event.key === "Tab") {
    context.onMenuClose(instance.name, false);
  }
}

export function renderMenu(instance, context) {
  const isOpen = context.openMenuName === instance.name;
  const trigger = element("button", {
    className: "button",
    text: "Actions",
    attributes: {
      type: "button",
      "aria-haspopup": "menu",
      "aria-expanded": String(isOpen),
      "aria-controls": "action-menu",
      "data-menu-for": instance.name,
    },
  });
  trigger.addEventListener("click", () => context.onMenuToggle(instance.name, false));
  trigger.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      context.onMenuToggle(instance.name, true);
    }
  });
  const nodes = [trigger];
  if (isOpen) {
    const items = menuEntriesOf(instance, context.blockedBy).map((item) => itemNode(item, instance, context));
    const list = element("ul", { className: "menu", attributes: { id: "action-menu", role: "menu", "aria-label": `Actions de ${instance.name}` } }, items);
    list.addEventListener("keydown", (event) => handleMenuKey(event, instance, context));
    nodes.push(list);
  }
  return element("div", { className: "menu-wrap" }, nodes);
}

export function renderPanelActions(instance, context) {
  const directAddress = directAddressOf(instance);
  const direct = directAddress === null ? null : element("a", {
    className: "meta",
    text: "Adresse directe",
    attributes: { href: directAddress, target: "_blank", rel: "noopener noreferrer" },
  });
  return element("div", { className: "action-bar" }, [
    renderPrimary(instance, context, "panel"),
    renderMenu(instance, context),
    direct,
  ]);
}
