import {
  FILTERS,
  filterCounts,
  instancesOf,
  projectCounts,
  readAtOf,
  renderGroups,
  visibleInstances,
} from "./instances.js";
import { renderPanel } from "./panel.js";
import { bannerMessage, createPoller, createRequestLedger } from "./state.js";
import { element, formatClock, hashForSelection, selectionFromHash } from "./view.js";

const BASE_TITLE = "devslot";
const ALL_PROJECTS_LABEL = "Tous les projets";

const page = {
  machine: document.getElementById("machine"),
  search: document.getElementById("search"),
  searchForm: document.getElementById("search-form"),
  readAt: document.getElementById("read-at"),
  refresh: document.getElementById("refresh"),
  alert: document.getElementById("alert"),
  alertText: document.getElementById("alert-text"),
  retry: document.getElementById("retry"),
  announce: document.getElementById("announce"),
  projects: document.getElementById("projects"),
  filters: document.getElementById("filters"),
  empty: document.getElementById("empty"),
  groups: document.getElementById("groups"),
  panel: document.getElementById("panel"),
};

const view = { state: null, filterId: "all", query: "", project: null, failure: null, lastSignature: "" };
const ledger = createRequestLedger();

function currentReadEnvironment() {
  return { isHidden: document.hidden, hasFocus: document.hasFocus() };
}

const poller = createPoller({
  fetchImpl: (...args) => fetch(...args),
  ledger,
  readEnvironment: currentReadEnvironment,
  onState(state) {
    view.state = state;
    view.failure = null;
    render();
  },
  onFailure(failure) {
    view.failure = failure;
    renderBanner();
  },
});

function listingOf() {
  return view.state?.listing ?? {};
}

function renderBanner() {
  const isFailed = view.failure !== null;
  document.body.dataset.offline = String(isFailed);
  if (!isFailed) {
    page.alert.hidden = true;
    return;
  }
  const message = bannerMessage(view.failure, formatClock(view.state?.read_at));
  if (page.alertText.textContent !== message) {
    page.alertText.textContent = message;
  }
  page.alert.hidden = false;
  if (view.failure.output) {
    page.alertText.title = view.failure.output;
  }
}

function renderHeader() {
  const machine = String(view.state.machine ?? "");
  page.machine.textContent = machine;
  document.title = machine ? `${BASE_TITLE} · ${machine}` : BASE_TITLE;
  page.readAt.textContent = formatClock(view.state.read_at) || "jamais";
}

function renderFilters(instances, readAt) {
  const counts = filterCounts(instances, readAt);
  const buttons = FILTERS.map((filter) => {
    const button = element("button", {
      className: "filter",
      text: `${filter.label} (${counts[filter.id]})`,
      attributes: { type: "button", "aria-pressed": String(view.filterId === filter.id) },
    });
    button.dataset.filter = filter.id;
    return button;
  });
  page.filters.replaceChildren(...buttons);
}

function projectButton(label, count, project) {
  const button = element("button", {
    className: "side-button",
    text: `${label} (${count})`,
    attributes: { type: "button", "aria-pressed": String(view.project === project) },
  });
  button.dataset.project = project ?? "";
  return element("li", {}, [button]);
}

function renderProjects(instances) {
  const items = projectCounts(instances).map(({ name, count }) => projectButton(name, count, name));
  page.projects.replaceChildren(projectButton(ALL_PROJECTS_LABEL, instances.length, null), ...items);
}

function selectedInstance(instances) {
  const name = selectionFromHash(location.hash);
  return instances.find((instance) => instance.name === name) ?? null;
}

function renderPanelFor(instance, context) {
  if (instance === null) {
    page.panel.hidden = true;
    page.panel.replaceChildren();
    return;
  }
  page.panel.replaceChildren(...renderPanel(instance, context));
  page.panel.hidden = false;
}

function renderEmpty(shown, total) {
  const message = total === 0 ? "Aucune instance sur cette machine." : "Aucune instance ne correspond.";
  page.empty.textContent = shown === 0 ? message : "";
  page.empty.hidden = shown !== 0;
}

function signatureOf() {
  const { listing, actions, read_at: readAtText, machine } = view.state;
  const minute = Math.floor(Date.parse(readAtText) / 60000);
  return JSON.stringify([listing, actions, machine, minute, view.filterId, view.query, view.project, location.hash]);
}

function focusKeyOf(node) {
  if (!(node instanceof HTMLElement)) {
    return null;
  }
  const { instance, filter, project } = node.dataset;
  return instance !== undefined || filter !== undefined || project !== undefined
    ? { instance, filter, project }
    : null;
}

function restoreFocus(key) {
  if (key === null) {
    return;
  }
  const selector = Object.entries(key)
    .filter(([, value]) => value !== undefined)
    .map(([name, value]) => `[data-${name}="${CSS.escape(value)}"]`)
    .join("");
  document.querySelector(selector)?.focus();
}

function render() {
  if (view.state === null) {
    return;
  }
  renderBanner();
  const signature = signatureOf();
  if (signature === view.lastSignature) {
    return;
  }
  view.lastSignature = signature;
  const focusKey = focusKeyOf(document.activeElement);
  const listing = listingOf();
  const instances = instancesOf(listing);
  const readAt = readAtOf(view.state);
  const shown = visibleInstances(instances, view, readAt);
  const selected = selectedInstance(instances);
  const context = {
    readAt,
    keptWorktrees: listing.kept_worktrees,
    selectedName: selected?.name ?? null,
    onClose: closePanel,
    onCopy: copyPath,
  };
  renderHeader();
  renderFilters(instances, readAt);
  renderProjects(instances);
  renderEmpty(shown.length, instances.length);
  page.groups.replaceChildren(...renderGroups(shown, context));
  renderPanelFor(selected, context);
  restoreFocus(focusKey);
}

function forceRender() {
  view.lastSignature = "";
  render();
}

function openPanel(name) {
  location.hash = hashForSelection(name);
}

function closePanel() {
  const name = selectionFromHash(location.hash);
  history.replaceState(null, "", location.pathname);
  forceRender();
  if (name !== null) {
    document.querySelector(`[data-instance="${CSS.escape(name)}"]`)?.focus();
  }
}

async function copyPath(path) {
  try {
    await navigator.clipboard.writeText(path);
    page.announce.textContent = "Chemin copié";
  } catch {
    page.announce.textContent = "Copie impossible";
  }
}

function handleListClick(event) {
  const row = event.target.closest("[data-instance]");
  if (row !== null) {
    openPanel(row.dataset.instance);
  }
}

function handleFilterClick(event) {
  const button = event.target.closest("[data-filter]");
  if (button === null) {
    return;
  }
  view.filterId = button.dataset.filter;
  forceRender();
}

function handleProjectClick(event) {
  const button = event.target.closest("[data-project]");
  if (button === null) {
    return;
  }
  view.project = button.dataset.project === "" ? null : button.dataset.project;
  forceRender();
}

function handleKeydown(event) {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    page.search.focus();
    page.search.select();
    return;
  }
  if (event.key === "Escape" && page.panel.contains(document.activeElement)) {
    closePanel();
  }
}

page.groups.addEventListener("click", handleListClick);
page.filters.addEventListener("click", handleFilterClick);
page.projects.addEventListener("click", handleProjectClick);
page.searchForm.addEventListener("submit", (event) => event.preventDefault());
page.search.addEventListener("input", () => {
  view.query = page.search.value;
  forceRender();
});
page.refresh.addEventListener("click", () => poller.refresh());
page.retry.addEventListener("click", () => poller.refresh());
document.addEventListener("keydown", handleKeydown);
window.addEventListener("hashchange", () => {
  forceRender();
  document.getElementById("panel-title")?.focus();
});
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    poller.schedule();
    return;
  }
  poller.refresh();
});
window.addEventListener("focus", poller.schedule);
window.addEventListener("blur", poller.schedule);

poller.refresh();
