import { appStatus, instancesOf } from "./instances.js";
import { UNKNOWN_TEXT, element, formatMemory, hashForSelection, safeLink } from "./view.js";

export const FAMILY_LABELS = { postgres: "PostgreSQL", redis: "Redis", mailpit: "Mailpit" };
export const SHARED_BOX_TEXT =
  "Un serveur par image, une base par instance. ds le crée au premier besoin d'une instance et le supprime quand plus aucune ne l'utilise. Arrêter une app ne le touche jamais.";
export const TUNNEL_NOTE =
  "À distance, l'adresse répond quand le tunnel d'une instance qui l'utilise est ouvert (lien Tunneler de l'instance).";
export const NOT_READ_TEXT = "Services pas encore lus (au prochain ds up).";
export const BUILT_IMAGE_TEXT = "construite par le projet";
export const COMMON_MAILBOX_TEXT = "boîte commune";

export function familyLabelOf(family) {
  return typeof family === "string" && Object.hasOwn(FAMILY_LABELS, family)
    ? FAMILY_LABELS[family]
    : UNKNOWN_TEXT;
}

export function serverStatusOf(state) {
  switch (state) {
    case "running":
      return { kind: "running", icon: "●", label: "En marche" };
    case "stopped":
      return { kind: "stopped", icon: "■", label: "Arrêté" };
    case "missing":
      return { kind: "failed", icon: "✕", label: "Conteneur introuvable" };
    default:
      return { kind: "unknown", icon: "?", label: UNKNOWN_TEXT };
  }
}

export function serviceStatusOf(running) {
  if (running === true) {
    return { kind: "running", icon: "●", label: "En marche" };
  }
  return running === false
    ? { kind: "stopped", icon: "■", label: "Arrêté" }
    : { kind: "unknown", icon: "?", label: UNKNOWN_TEXT };
}

export function runningServerCount(listing) {
  const servers = Array.isArray(listing?.shared) ? listing.shared : [];
  return servers.filter((server) => server.state === "running").length;
}

export function usageDetailOf(shared, family) {
  const parts = [];
  if (typeof shared.database === "string") {
    parts.push(`base ${shared.database}`);
  }
  if (typeof shared.test_database === "string") {
    parts.push(`base de test ${shared.test_database}`);
  }
  if (Number.isInteger(shared.redis_db)) {
    parts.push(`REDIS_DB ${shared.redis_db}`);
  }
  if (parts.length > 0) {
    return parts.join(", ");
  }
  return family === "mailpit" ? COMMON_MAILBOX_TEXT : UNKNOWN_TEXT;
}

function uniqueDetails(ports, family) {
  return [...new Set(ports.map((port) => usageDetailOf(port.shared, family)))];
}

function usageOf(instance, server, readAt) {
  const ports = (instance.ports ?? []).filter((port) => port.shared?.server === server.name);
  if (ports.length === 0) {
    return null;
  }
  const status = appStatus(instance, readAt);
  return {
    instance: instance.name,
    details: uniqueDetails(ports, server.family).join(" ; "),
    appStatus: { kind: status.kind, icon: status.icon, label: status.detail === "" ? status.label : `${status.label} · ${status.detail}` },
    tunnelerUrl: safeLink(instance.tunneler?.url, "tunneler"),
  };
}

export function portsOfServer(server) {
  return (Array.isArray(server.ports) ? server.ports : [])
    .filter((port) => Number.isInteger(port.port))
    .map((port) => ({ port: port.port, target: port.target ?? null, href: safeLink(port.url, "local") }));
}

export function sharedServersOf(listing, readAt) {
  const servers = Array.isArray(listing?.shared) ? listing.shared : [];
  const instances = instancesOf(listing);
  return servers.map((server) => ({
    name: String(server.name ?? UNKNOWN_TEXT),
    image: typeof server.image === "string" ? server.image : UNKNOWN_TEXT,
    familyLabel: familyLabelOf(server.family),
    status: serverStatusOf(server.state),
    memory: server.state === "running" ? formatMemory(server.memory_bytes) : "",
    ports: portsOfServer(server),
    users: instances.map((instance) => usageOf(instance, server, readAt)).filter(Boolean),
  }));
}

export function imageTextOf(service) {
  if (typeof service.image === "string") {
    return service.image;
  }
  return service.build === true ? BUILT_IMAGE_TEXT : UNKNOWN_TEXT;
}

function ownPortsOf(instance, service) {
  return (instance.ports ?? [])
    .filter((port) => port.kind === "service" && port.service === service.name && !port.shared)
    .map((port) => ({ port: port.port, target: port.target ?? null, href: safeLink(port.url, "local") }));
}

export function ownServicesOf(instance) {
  if (!Array.isArray(instance.services)) {
    return null;
  }
  return instance.services.map((service) => ({
    name: String(service.name ?? UNKNOWN_TEXT),
    imageText: imageTextOf(service),
    status: serviceStatusOf(service.running),
    ports: ownPortsOf(instance, service),
  }));
}

export function ownServiceGroupsOf(listing) {
  return instancesOf(listing).map((instance) => ({ instance: instance.name, services: ownServicesOf(instance) }));
}

function statusNode(status) {
  const icon = element("span", { className: "status-icon", text: status.icon, attributes: { "aria-hidden": "true" } });
  return element("span", { className: `status status-${status.kind}` }, [icon, element("span", { text: status.label })]);
}

function headerRow(labels) {
  const cells = labels.map((label) => element("th", { text: label, attributes: { scope: "col" } }));
  return element("thead", {}, [element("tr", {}, cells)]);
}

function table(caption, labels, rows) {
  return element("table", { className: "ports" }, [
    element("caption", { className: "visually-hidden", text: caption }),
    headerRow(labels),
    element("tbody", {}, rows),
  ]);
}

function openLink(href, label) {
  return element("a", {
    text: "Ouvrir",
    attributes: {
      href,
      target: "_blank",
      rel: "noopener noreferrer",
      "aria-label": `Ouvrir ${label} (nouvel onglet)`,
    },
  });
}

function portText(port) {
  return port.target === null ? String(port.port) : `${port.port} (conteneur ${port.target})`;
}

function portNodes(ports, label) {
  if (ports.length === 0) {
    return [element("span", { className: "meta", text: "aucun port publié" })];
  }
  return ports.map((port) =>
    element("span", { className: "port-item" }, [
      element("span", { text: portText(port) }),
      port.href === null ? null : openLink(port.href, `${label}, port ${port.port}`),
    ]),
  );
}

function userRow(user) {
  const name = element("a", { text: user.instance, attributes: { href: hashForSelection(user.instance) } });
  const appCell = statusNode(user.appStatus);
  const tunnel =
    user.tunnelerUrl === null ? null : element("a", { text: "Tunneler", attributes: { href: user.tunnelerUrl } });
  return element("tr", {}, [
    element("th", { attributes: { scope: "row" } }, [name]),
    element("td", { text: user.details }),
    element("td", {}, [appCell]),
    element("td", {}, [tunnel]),
  ]);
}

function usersNode(server) {
  if (server.users.length === 0) {
    return element("p", { className: "meta", text: "Aucune instance ne l'utilise." });
  }
  return table(
    `Instances qui utilisent ${server.name}`,
    ["Instance", "Base", "App", "Tunneler"],
    server.users.map(userRow),
  );
}

function serverBlock(server, index) {
  const titleId = `shared-server-${index}`;
  const facts = [
    server.familyLabel,
    server.image,
    server.memory === "" ? null : `mémoire ${server.memory}`,
    `${server.users.length} instance${server.users.length > 1 ? "s" : ""}`,
  ].filter(Boolean);
  return element("section", { className: "service-block", attributes: { "aria-labelledby": titleId } }, [
    element("h4", { text: server.name, attributes: { id: titleId } }),
    element("p", { className: "meta" }, [statusNode(server.status), element("span", { text: ` · ${facts.join(" · ")}` })]),
    element("p", {}, [element("span", { text: "Ports : " }), ...portNodes(server.ports, server.name)]),
    usersNode(server),
    element("p", { className: "meta", text: TUNNEL_NOTE }),
  ]);
}

function sharedSection(servers) {
  const body =
    servers.length === 0
      ? [element("p", { className: "meta", text: "Aucun serveur partagé pour l'instant." })]
      : servers.map(serverBlock);
  return element("section", { attributes: { "aria-labelledby": "shared-title" } }, [
    element("h3", { text: "Serveurs partagés", attributes: { id: "shared-title" } }),
    element("p", { className: "service-box", text: SHARED_BOX_TEXT }),
    ...body,
  ]);
}

function ownRow(service) {
  return element("tr", {}, [
    element("th", { text: service.name, attributes: { scope: "row" } }),
    element("td", { text: service.imageText }),
    element("td", {}, [statusNode(service.status)]),
    element("td", {}, portNodes(service.ports, service.name)),
  ]);
}

function ownBlock(group, index) {
  const titleId = `own-instance-${index}`;
  const name = element("a", { text: group.instance, attributes: { href: hashForSelection(group.instance) } });
  const body =
    group.services === null
      ? element("p", { className: "meta", text: NOT_READ_TEXT })
      : group.services.length === 0
        ? element("p", { className: "meta", text: "Aucun service compose." })
        : table(`Services de ${group.instance}`, ["Service", "Image", "État", "Ports"], group.services.map(ownRow));
  return element("section", { className: "service-block", attributes: { "aria-labelledby": titleId } }, [
    element("h4", { attributes: { id: titleId } }, [name]),
    body,
  ]);
}

function ownSection(groups) {
  const body =
    groups.length === 0
      ? [element("p", { className: "meta", text: "Aucune instance sur cette machine." })]
      : groups.map(ownBlock);
  return element("section", { attributes: { "aria-labelledby": "own-title" } }, [
    element("h3", { text: "Services des instances", attributes: { id: "own-title" } }),
    ...body,
  ]);
}

export function servicesSignatureOf(listing, readAt) {
  return JSON.stringify([sharedServersOf(listing, readAt), ownServiceGroupsOf(listing)]);
}

export const SERVICES_TITLE_ID = "services-title";

export function renderServicesPage(listing, readAt) {
  return [
    element("h2", { text: "Services", attributes: { id: SERVICES_TITLE_ID, tabindex: "-1" } }),
    sharedSection(sharedServersOf(listing, readAt)),
    ownSection(ownServiceGroupsOf(listing)),
  ];
}
