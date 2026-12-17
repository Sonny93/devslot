const MINUTE_MS = 60 * 1000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const MEBIBYTE = 1024 * 1024;
const GIBIBYTE = 1024 * MEBIBYTE;
const LOCAL_LABEL_PATTERN = /^[a-z0-9-]{1,63}\.localhost$/;

export const UNKNOWN_TEXT = "inconnu";

export function foldText(text) {
  return String(text ?? "")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();
}

export function parseTime(text) {
  if (typeof text !== "string") {
    return null;
  }
  const milliseconds = Date.parse(text);
  return Number.isNaN(milliseconds) ? null : milliseconds;
}

export function elapsedMilliseconds(sinceText, readAtText) {
  const since = parseTime(sinceText);
  const readAt = parseTime(readAtText);
  if (since === null || readAt === null) {
    return null;
  }
  return Math.max(0, readAt - since);
}

export function formatDuration(milliseconds) {
  if (milliseconds === null || milliseconds === undefined) {
    return "";
  }
  if (milliseconds < MINUTE_MS) {
    return "moins d'une minute";
  }
  if (milliseconds < HOUR_MS) {
    return `${Math.floor(milliseconds / MINUTE_MS)} min`;
  }
  if (milliseconds < DAY_MS) {
    return `${Math.floor(milliseconds / HOUR_MS)} h`;
  }
  return `${Math.floor(milliseconds / DAY_MS)} j`;
}

export function formatMemory(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return "";
  }
  if (bytes >= GIBIBYTE) {
    return `${(bytes / GIBIBYTE).toFixed(1).replace(".", ",")} Go`;
  }
  return `${Math.round(bytes / MEBIBYTE)} Mo`;
}

function parseUrl(text) {
  if (typeof text !== "string") {
    return null;
  }
  try {
    const url = new URL(text);
    return url.username === "" && url.password === "" ? url : null;
  } catch {
    return null;
  }
}

function isLocalHost(hostname) {
  return hostname === "localhost" || LOCAL_LABEL_PATTERN.test(hostname);
}

function isLocalLink(url) {
  return url.protocol === "http:" && isLocalHost(url.hostname) && /^\d+$/.test(url.port);
}

/**
 * The address to link to, or null when the text must stay plain text.
 * kind: "ticket" (https), "local" (an instance or port address), "tunneler".
 */
export function safeLink(text, kind) {
  const url = parseUrl(text);
  if (url === null) {
    return null;
  }
  if (kind === "ticket") {
    return url.protocol === "https:" ? url.href : null;
  }
  if (kind === "local") {
    return isLocalLink(url) ? url.href : null;
  }
  if (kind === "tunneler") {
    return url.protocol === "tunneler:" ? url.href : null;
  }
  return null;
}

export function ticketUrlOf(instance) {
  const url = instance.ticket?.url;
  return typeof url === "string" ? url : null;
}

export function ticketDomain(text) {
  const url = parseUrl(text);
  return url === null ? null : url.hostname;
}

export function formatClock(text) {
  const milliseconds = parseTime(text);
  if (milliseconds === null) {
    return "";
  }
  return new Date(milliseconds).toLocaleTimeString("fr-FR");
}

export function selectionFromHash(hash) {
  const match = /^#instance=([^&]+)$/.exec(hash ?? "");
  if (match === null) {
    return null;
  }
  try {
    return decodeURIComponent(match[1]);
  } catch {
    return null;
  }
}

export function hashForSelection(name) {
  return `#instance=${encodeURIComponent(name)}`;
}

export function element(tag, options = {}, children = []) {
  const node = document.createElement(tag);
  if (options.className) {
    node.className = options.className;
  }
  if (options.text !== undefined) {
    node.textContent = options.text;
  }
  for (const [name, value] of Object.entries(options.attributes ?? {})) {
    node.setAttribute(name, value);
  }
  node.append(...children.filter(Boolean));
  return node;
}

export function linkOrText(text, href, isExternal) {
  if (href === null) {
    return element("span", { text });
  }
  const attributes = { href };
  if (isExternal) {
    attributes.target = "_blank";
    attributes.rel = "noopener noreferrer";
  }
  return element("a", { text, attributes });
}

export const SERVICES_HASH = "#services";

export function pageFromHash(hash) {
  return hash === SERVICES_HASH ? "services" : "instances";
}
