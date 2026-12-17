import { appStatus, keptNoteOf, servicesOf } from "./instances.js";
import {
  UNKNOWN_TEXT,
  element,
  elapsedMilliseconds,
  formatDuration,
  formatMemory,
  linkOrText,
  safeLink,
  ticketDomain,
  ticketUrlOf,
} from "./view.js";

function definition(term, ...contents) {
  const nodes = contents.filter(Boolean);
  if (nodes.length === 0) {
    return [];
  }
  return [element("dt", { text: term }), element("dd", {}, nodes)];
}

function text(value) {
  return value ? element("span", { text: value }) : null;
}

function statusText(instance, readAt) {
  const status = appStatus(instance, readAt);
  return status.detail === "" ? status.label : `${status.label} · ${status.detail}`;
}

function activityText(instance, readAt) {
  if (!instance.last_activity) {
    return null;
  }
  const idle = elapsedMilliseconds(instance.last_activity, readAt);
  return idle === null ? null : `il y a ${formatDuration(idle)}`;
}

function sessionsNode(instance) {
  const sessions = instance.sessions ?? [];
  if (sessions.length === 0) {
    return null;
  }
  return element(
    "ul",
    { className: "plain-list" },
    sessions.map((session) =>
      element("li", { text: session.title ?? session.id ?? UNKNOWN_TEXT }),
    ),
  );
}

function ticketNode(instance) {
  const href = safeLink(ticketUrlOf(instance), "ticket");
  const domain = ticketDomain(ticketUrlOf(instance));
  return href === null || domain === null ? null : linkOrText(domain, href, true);
}

function serviceState(running) {
  if (running === true) {
    return "en marche";
  }
  return running === false ? "arrêté" : UNKNOWN_TEXT;
}

function servicesNode(instance) {
  const { own, shared } = servicesOf(instance);
  const lines = [
    ...own.map((service) => `${service.name} : ${serviceState(service.running)}`),
    ...shared.map((service) => `${service.name} : partagé (port ${service.port})`),
  ];
  if (lines.length === 0) {
    return null;
  }
  return element(
    "ul",
    { className: "plain-list" },
    lines.map((line) => element("li", { text: line })),
  );
}

function portTarget(port) {
  if (port.service) {
    return port.target ? `${port.service} (${port.target})` : port.service;
  }
  return port.kind === "web" ? "web" : "";
}

function portsNode(instance) {
  const ports = instance.ports ?? [];
  if (ports.length === 0) {
    return null;
  }
  const head = element("thead", {}, [
    element("tr", {}, ["Variable", "Port", "Service ou cible", "Lien"].map((title) =>
      element("th", { text: title, attributes: { scope: "col" } }),
    )),
  ]);
  const rows = ports.map((port) =>
    element("tr", {}, [
      element("td", { text: port.var }),
      element("td", { text: String(port.port) }),
      element("td", { text: portTarget(port) }),
      element("td", {}, [port.url ? linkOrText(port.url, safeLink(port.url, "local"), true) : null]),
    ]),
  );
  return element("table", { className: "ports" }, [head, element("tbody", {}, rows)]);
}

function pathNode(instance, onCopy) {
  const copy = element("button", { className: "small-button", text: "Copier", attributes: { type: "button" } });
  copy.addEventListener("click", () => onCopy(instance.path));
  return element("span", { className: "path-line" }, [
    element("code", { text: instance.path }),
    copy,
  ]);
}

export function renderPanel(instance, context) {
  const { readAt, keptWorktrees, onClose, onCopy } = context;
  const note = keptNoteOf(instance, keptWorktrees);
  const title = element("h2", { text: instance.name, attributes: { id: "panel-title", tabindex: "-1" } });
  const close = element("button", { className: "small-button", text: "Fermer", attributes: { type: "button" } });
  close.addEventListener("click", onClose);
  const memory = instance.app?.memory_bytes != null ? formatMemory(instance.app.memory_bytes) : null;
  const list = element("dl", { className: "facts" }, [
    ...definition("Description", text(instance.description)),
    ...definition("Session", sessionsNode(instance)),
    ...definition("Ticket", ticketNode(instance)),
    ...definition("Activité", text(activityText(instance, readAt))),
    ...definition("État", text(statusText(instance, readAt))),
    ...definition("Mémoire", text(memory)),
    ...definition("Services", servicesNode(instance)),
    ...definition("Branche", text(instance.branch)),
    ...definition("Chemin", pathNode(instance, onCopy)),
    ...definition("Ports", portsNode(instance)),
  ]);
  return [
    element("div", { className: "panel-head" }, [title, close]),
    note ? element("p", { className: "row-note", text: note }) : null,
    element("div", { attributes: { id: "panel-actions" } }, [context.renderPanelActions?.(instance)]),
    list,
    element("div", { attributes: { id: "panel-log" } }, [context.renderPanelLog?.(instance)]),
  ].filter(Boolean);
}
