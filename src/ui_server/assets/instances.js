import {
  UNKNOWN_TEXT,
  element,
  elapsedMilliseconds,
  foldText,
  formatDuration,
  formatMemory,
  linkOrText,
  parseTime,
  safeLink,
  ticketDomain,
  ticketUrlOf,
} from "./view.js";
import { pendingActionOf } from "./state.js";

export const INACTIVITY_THRESHOLD_DAYS = 7;
const DAY_MS = 24 * 60 * 60 * 1000;
const LIVE_STATES = ["running", "starting", "stopping"];
const KNOWN_STATES = [...LIVE_STATES, "stopped", "failed"];
const NO_PROJECT_NAME = "(sans projet)";
const FAILURE_TEXTS = {
  "exit-code": "code de sortie",
  signal: "tué par un signal",
  "oom-kill": "mémoire épuisée",
  timeout: "délai dépassé",
  "core-dump": "plantage (core dump)",
  other: "autre cause",
};

export const FILTERS = [
  { id: "all", label: "Tous" },
  { id: "running", label: "En marche" },
  { id: "inactive", label: "Inactifs" },
];

export function instancesOf(listing) {
  return Array.isArray(listing?.instances) ? listing.instances : [];
}

export function projectOf(instance) {
  return typeof instance.project === "string" && instance.project !== ""
    ? instance.project
    : NO_PROJECT_NAME;
}

function webPorts(instance) {
  return (instance.ports ?? []).filter((port) => port.kind === "web");
}

export function foreignListener(instance) {
  const webNumbers = webPorts(instance).map((port) => port.port);
  return (instance.other_listeners ?? []).find((listener) => webNumbers.includes(listener.port)) ?? null;
}

function isAppAlive(instance) {
  return instance.app != null && LIVE_STATES.includes(instance.app.state);
}

export function isRunning(instance) {
  return isAppAlive(instance) || foreignListener(instance) !== null;
}

export function isInactive(instance, readAtText) {
  if (instance.worktree !== true || isRunning(instance)) {
    return false;
  }
  if ((instance.sessions ?? []).length > 0) {
    return false;
  }
  const idle = elapsedMilliseconds(instance.last_activity, readAtText);
  return idle !== null && idle >= INACTIVITY_THRESHOLD_DAYS * DAY_MS;
}

export function inactiveDays(instance, readAtText) {
  const idle = elapsedMilliseconds(instance.last_activity, readAtText);
  return idle === null ? null : Math.floor(idle / DAY_MS);
}

export function matchesFilter(instance, filterId, readAtText) {
  if (filterId === "running") {
    return isRunning(instance);
  }
  if (filterId === "inactive") {
    return isInactive(instance, readAtText);
  }
  return true;
}

export function matchesSearch(instance, query) {
  const needle = foldText(query).trim();
  if (needle === "") {
    return true;
  }
  const haystack = [projectOf(instance), instance.name, instance.branch, instance.description];
  return haystack.some((text) => foldText(text).includes(needle));
}

export function visibleInstances(instances, { filterId, query, project }, readAtText) {
  return instances.filter(
    (instance) =>
      (project === null || projectOf(instance) === project) &&
      matchesFilter(instance, filterId, readAtText) &&
      matchesSearch(instance, query),
  );
}

export function groupByProject(instances) {
  const groups = new Map();
  for (const instance of instances) {
    const name = projectOf(instance);
    groups.set(name, [...(groups.get(name) ?? []), instance]);
  }
  return [...groups.entries()]
    .map(([name, members]) => ({ name, instances: members }))
    .sort((left, right) => left.name.localeCompare(right.name));
}

export function filterCounts(instances, readAtText) {
  return Object.fromEntries(
    FILTERS.map((filter) => [
      filter.id,
      instances.filter((instance) => matchesFilter(instance, filter.id, readAtText)).length,
    ]),
  );
}

export function appStatus(instance, readAtText) {
  const pending = pendingActionOf(instance.name);
  if (pending !== null) {
    return { kind: "pending", icon: "…", label: pending, detail: "" };
  }
  const app = instance.app;
  if (app === undefined) {
    return { kind: "none", icon: "–", label: "Pas d'app", detail: "" };
  }
  if (app === null) {
    return { kind: "unknown", icon: "?", label: "État inconnu (systemd n'a pas répondu)", detail: "" };
  }
  const listener = foreignListener(instance);
  if (app.state !== "running" && listener !== null) {
    return {
      kind: "foreign",
      icon: "◆",
      label: "Hors devslot",
      detail: `${listener.comm ?? UNKNOWN_TEXT} (pid ${listener.pid ?? UNKNOWN_TEXT})`,
    };
  }
  return knownStatus(app, readAtText);
}

function knownStatus(app, readAtText) {
  const duration = formatDuration(elapsedMilliseconds(app.since, readAtText));
  const since = duration === "" ? "" : `depuis ${duration}`;
  switch (app.state) {
    case "running":
      return { kind: "running", icon: "●", label: "En marche", detail: since };
    case "starting":
      return { kind: "starting", icon: "◐", label: "Démarrage", detail: since };
    case "stopping":
      return { kind: "stopping", icon: "◑", label: "Arrêt", detail: since };
    case "stopped":
      return { kind: "stopped", icon: "■", label: "Arrêtée", detail: since };
    case "failed":
      return { kind: "failed", icon: "✕", label: "Échec", detail: failureText(app) };
    default:
      return { kind: "unknown", icon: "?", label: UNKNOWN_TEXT, detail: "" };
  }
}

export function isKnownState(state) {
  return KNOWN_STATES.includes(state);
}

function failureText(app) {
  const reason = FAILURE_TEXTS[app.failure];
  if (reason === undefined) {
    return `cause ${UNKNOWN_TEXT}`;
  }
  return app.failure === "exit-code" && app.exit_status != null
    ? `${reason} ${app.exit_status}`
    : reason;
}

export function keptNoteOf(instance, keptWorktrees) {
  const entry = (keptWorktrees ?? []).find((kept) => kept.instance === instance.name);
  if (entry === undefined) {
    return null;
  }
  return `Gardé par devslot le ${entry.date} : ${entry.reason}`;
}

export function servicesOf(instance) {
  const own = Array.isArray(instance.services) ? instance.services : [];
  const shared = (instance.ports ?? [])
    .filter((port) => port.shared)
    .map((port) => ({ name: port.service ?? port.var, port: port.port }));
  return { own, shared };
}

export function projectCounts(instances) {
  return groupByProject(instances).map((group) => ({
    name: group.name,
    count: group.instances.length,
  }));
}

export function readAtOf(state) {
  return parseTime(state.read_at) === null ? null : state.read_at;
}

function badge(text) {
  return element("span", { className: "badge", text });
}

function statusNode(status) {
  const icon = element("span", { className: "status-icon", text: status.icon, attributes: { "aria-hidden": "true" } });
  const text = status.detail === "" ? status.label : `${status.label} · ${status.detail}`;
  return element("span", { className: `status status-${status.kind}` }, [icon, element("span", { text })]);
}

function webPortLink(instance) {
  const port = webPorts(instance)[0];
  if (port === undefined) {
    return null;
  }
  return element("span", { className: "meta" }, [
    document.createTextNode("port "),
    linkOrText(String(port.port), safeLink(port.url, "local"), true),
  ]);
}

function ticketNode(instance) {
  const href = safeLink(ticketUrlOf(instance), "ticket");
  const domain = ticketDomain(ticketUrlOf(instance));
  if (href === null || domain === null) {
    return null;
  }
  return element("span", { className: "meta" }, [linkOrText(domain, href, true)]);
}

function sessionTitle(instance) {
  const titled = (instance.sessions ?? []).find((session) => session.title);
  return titled ? element("span", { className: "meta", text: `session : ${titled.title}` }) : null;
}

export function renderRow(instance, context) {
  const { readAt, keptWorktrees, selectedName } = context;
  const days = inactiveDays(instance, readAt);
  const name = element("button", {
    className: "row-name",
    text: instance.name,
    attributes: { type: "button", "aria-expanded": String(selectedName === instance.name), "aria-controls": "panel" },
  });
  name.dataset.instance = instance.name;
  const headline = element("div", { className: "row-line" }, [
    name,
    instance.worktree === false ? badge("principal") : null,
    isInactive(instance, readAt) ? badge(`inactif depuis ${days} j`) : null,
    ticketNode(instance),
    instance.description ? element("span", { className: "meta", text: instance.description }) : null,
  ]);
  const details = element("div", { className: "row-line row-details" }, [
    statusNode(appStatus(instance, readAt)),
    instance.branch ? element("span", { className: "meta", text: instance.branch }) : null,
    instance.app?.memory_bytes != null
      ? element("span", { className: "meta", text: formatMemory(instance.app.memory_bytes) })
      : null,
    sessionTitle(instance),
    webPortLink(instance),
    context.renderRowActions ? context.renderRowActions(instance) : null,
  ]);
  const note = keptNoteOf(instance, keptWorktrees);
  const item = element("li", { className: "row" }, [
    headline,
    details,
    note ? element("p", { className: "row-note", text: note }) : null,
  ]);
  if (selectedName === instance.name) {
    item.classList.add("row-selected");
  }
  if (context.isBusy?.(instance.name)) {
    item.setAttribute("aria-busy", "true");
  }
  return item;
}

export function renderGroups(instances, context) {
  return groupByProject(instances).map((group, index) => {
    const titleId = `project-${index}`;
    return element("section", { className: "group", attributes: { "aria-labelledby": titleId } }, [
      element("h2", { className: "group-title", text: group.name, attributes: { id: titleId } }),
      element(
        "ul",
        { className: "rows" },
        group.instances.map((instance) => renderRow(instance, context)),
      ),
    ]);
  });
}
