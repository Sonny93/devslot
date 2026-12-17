import {
  FILTERS,
  filterCounts,
  instancesOf,
  projectCounts,
  readAtOf,
  renderGroups,
  visibleInstances,
} from "./instances.js";
import {
  ACTIONS,
  REMOVE_ENTRY_ID,
  blockedByOf,
  outputNoteOf,
  postAction,
  renderPanelActions,
  renderPrimary,
} from "./actions.js";
import { logAvailabilityOf, readLogs, renderLog } from "./logs.js";
import { renderPanel } from "./panel.js";
import {
  CHANGED_MESSAGE,
  blockerSentence,
  cancelLabelOf,
  postRemoval,
  readRemoval,
  removalBlockOf,
  removalBodyOf,
  removalButtonNodesOf,
  removalStatusOf,
} from "./removal.js";
import {
  bannerMessage,
  clearPendingAction,
  createPoller,
  createRequestLedger,
  pendingActionOf,
  pendingSnapshot,
  setPendingAction,
} from "./state.js";
import { SERVICES_TITLE_ID, renderServicesPage, runningServerCount, servicesSignatureOf } from "./services.js";
import { element, formatClock, hashForSelection, pageFromHash, selectionFromHash } from "./view.js";

const BASE_TITLE = "devslot";
const ALL_PROJECTS_LABEL = "Tous les projets";
const BYTES_PER_MEBIBYTE = 1024 * 1024;
const ANNOUNCE_DELAY_MS = 50;
const RESULT_ANNOUNCE_DELAY_MS = 600;
let announceTimer = null;

const page = {
  machine: document.getElementById("machine"),
  search: document.getElementById("search"),
  searchForm: document.getElementById("search-form"),
  readAt: document.getElementById("read-at"),
  refresh: document.getElementById("refresh"),
  alert: document.getElementById("alert"),
  alertText: document.getElementById("alert-text"),
  alertOutput: document.getElementById("alert-output"),
  retry: document.getElementById("retry"),
  announce: document.getElementById("announce"),
  projects: document.getElementById("projects"),
  filters: document.getElementById("filters"),
  empty: document.getElementById("empty"),
  groups: document.getElementById("groups"),
  instancesPage: document.getElementById("instances-page"),
  servicesPage: document.getElementById("services-page"),
  servicesLink: document.getElementById("services-link"),
  panel: document.getElementById("panel"),
  result: document.getElementById("action-result"),
  resultMessage: document.getElementById("action-result-message"),
  resultDetails: document.getElementById("action-result-details"),
  resultOutput: document.getElementById("action-result-output"),
  resultCopy: document.getElementById("action-result-copy"),
  resultClose: document.getElementById("action-result-close"),
  content: document.getElementById("content"),
  removal: document.getElementById("removal"),
  removalTitle: document.getElementById("removal-title"),
  removalStatus: document.getElementById("removal-status"),
  removalBody: document.getElementById("removal-body"),
  removalButtons: document.getElementById("removal-buttons"),
  removalCancel: document.getElementById("removal-cancel"),
};

const view = {
  state: null,
  filterId: "all",
  query: "",
  project: null,
  failure: null,
  lastSignature: "",
  openMenuName: null,
  result: null,
  focusOpenFor: null,
  log: null,
  removal: null,
  removalSignature: "",
  servicesSignature: "",
};
let logCounter = 0;
let removalCounter = 0;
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
    if (view.result?.kind === "unknown") {
      view.result = null;
    }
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
  const output = view.failure.output ?? "";
  if (page.alertOutput.textContent !== output) {
    page.alertOutput.textContent = output;
  }
  page.alertOutput.hidden = output === "";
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

function renderPages(listing, readAt) {
  const isServices = pageFromHash(location.hash) === "services";
  page.instancesPage.hidden = isServices;
  page.servicesPage.hidden = !isServices;
  page.servicesLink.textContent = `Services (${runningServerCount(listing)} en marche)`;
  if (!isServices) {
    page.servicesLink.removeAttribute("aria-current");
    page.servicesPage.replaceChildren();
    view.servicesSignature = "";
    return;
  }
  page.servicesLink.setAttribute("aria-current", "page");
  document.title = `Services · ${document.title}`;
  const signature = servicesSignatureOf(listing, readAt);
  if (signature === view.servicesSignature) {
    return;
  }
  view.servicesSignature = signature;
  page.servicesPage.replaceChildren(...renderServicesPage(listing, readAt));
}

function selectedInstance(instances) {
  const name = selectionFromHash(location.hash);
  return instances.find((instance) => instance.name === name) ?? null;
}

function renderPanelFor(instance, context) {
  if (instance === null) {
    page.panel.hidden = true;
    page.panel.replaceChildren();
    page.panel.removeAttribute("aria-busy");
    return;
  }
  const previousScroll = page.panel.querySelector("[data-log-region]")?.scrollTop ?? 0;
  page.panel.replaceChildren(...renderPanel(instance, context));
  page.panel.hidden = false;
  placeLogScroll(previousScroll);
  if (context.isBusy(instance.name)) {
    page.panel.setAttribute("aria-busy", "true");
    return;
  }
  page.panel.removeAttribute("aria-busy");
}

function placeLogScroll(previousScroll) {
  const region = page.panel.querySelector("[data-log-region]");
  if (region === null) {
    return;
  }
  if (view.log?.isFresh) {
    view.log.isFresh = false;
    region.scrollTop = region.scrollHeight;
    return;
  }
  region.scrollTop = previousScroll;
}

function syncLog(instance) {
  if (instance === null || logAvailabilityOf(instance) !== "readable") {
    view.log = null;
    return;
  }
  if (view.log?.name !== instance.name) {
    startLogRead(instance.name, false);
  }
}

async function startLogRead(name, isReread) {
  logCounter += 1;
  const stamp = logCounter;
  view.log = { name, stamp, status: "loading", lines: [], readAt: "", message: "", isFresh: false };
  if (isReread) {
    forceRender();
  }
  const outcome = await readLogs((...args) => fetch(...args), name);
  if (view.log?.stamp !== stamp) {
    return;
  }
  const readAt = new Date().toISOString();
  view.log =
    outcome.kind === "ready"
      ? { ...view.log, status: "ready", lines: outcome.lines, readAt, isFresh: true }
      : { ...view.log, status: "error", message: outcome.message, readAt };
  forceRender();
  if (outcome.kind === "error") {
    announce(outcome.message);
  } else {
    announce(isReread ? "Journal relu" : "Journal lu");
  }
}

function renderResult() {
  const result = view.result;
  page.result.hidden = result === null;
  if (result === null) {
    return;
  }
  page.resultMessage.textContent = result.message;
  page.resultOutput.textContent = outputNoteOf(result.output);
  page.resultDetails.hidden = result.output === "";
  page.resultCopy.hidden = result.output === "";
}

function actionContextFor(name) {
  return {
    blockedBy: blockedByOf(name, {
      isOffline: view.failure !== null,
      isPending: pendingActionOf(name) !== null,
      runningActions: view.state?.actions,
    }),
    openMenuName: view.openMenuName,
    onAction: performAction,
    onMenuAction: runMenuAction,
    onMenuToggle: toggleMenu,
    onMenuClose: closeMenu,
  };
}

function isBusy(name) {
  return actionContextFor(name).blockedBy === "busy";
}

function renderEmpty(shown, total) {
  const message = total === 0 ? "Aucune instance sur cette machine." : "Aucune instance ne correspond.";
  page.empty.textContent = shown === 0 ? message : "";
  page.empty.hidden = shown !== 0;
}

function roundVolatileValue(key, value) {
  return key === "memory_bytes" && typeof value === "number" ? Math.round(value / BYTES_PER_MEBIBYTE) : value;
}

function signatureOf() {
  const { listing, actions, read_at: readAtText, machine } = view.state;
  const minute = Math.floor(Date.parse(readAtText) / 60000);
  const actionParts = [pendingSnapshot(), view.failure !== null, view.openMenuName, view.result];
  const logPart = view.log === null ? null : [view.log.name, view.log.stamp, view.log.status];
  const parts = [listing, actions, machine, minute, view.filterId, view.query, view.project, location.hash, actionParts, logPart];
  return JSON.stringify(parts, roundVolatileValue);
}

const FOCUSABLE_SELECTOR = "a[href], button, [tabindex]";

function focusRegions() {
  return [page.groups, page.panel, page.filters, page.projects, page.servicesPage];
}

function focusPositionOf(node) {
  const regions = focusRegions();
  const regionIndex = regions.findIndex((region) => region.contains(node));
  if (regionIndex < 0) {
    return null;
  }
  const focusables = [...regions[regionIndex].querySelectorAll(FOCUSABLE_SELECTOR)];
  return { regionIndex, index: focusables.indexOf(node) };
}

function restoreFocus(position) {
  if (position === null || position.index < 0) {
    return;
  }
  const region = focusRegions()[position.regionIndex];
  const focusables = region.querySelectorAll(FOCUSABLE_SELECTOR);
  focusables[Math.min(position.index, focusables.length - 1)]?.focus();
}

function render() {
  if (view.state === null) {
    return;
  }
  renderBanner();
  syncRemovalDialog();
  syncLog(selectedInstance(instancesOf(listingOf())));
  const signature = signatureOf();
  if (signature === view.lastSignature) {
    return;
  }
  view.lastSignature = signature;
  const focusPosition = focusPositionOf(document.activeElement);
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
    isBusy,
    renderRowActions: (instance) => renderPrimary(instance, actionContextFor(instance.name), "row"),
    renderPanelActions: (instance) => renderPanelActions(instance, actionContextFor(instance.name)),
    renderPanelLog: (instance) => renderLog(instance, view.log, logHandlers),
  };
  renderHeader();
  renderFilters(instances, readAt);
  renderProjects(instances);
  renderEmpty(shown.length, instances.length);
  page.groups.replaceChildren(...renderGroups(shown, context));
  renderPages(listing, readAt);
  renderPanelFor(selected, context);
  renderResult();
  restoreFocus(focusPosition);
  focusOpenWhenReady();
}

function focusOpenWhenReady() {
  const wanted = view.focusOpenFor;
  if (wanted === null) {
    return;
  }
  const active = document.activeElement;
  const isNeutral = active === document.body || active?.dataset?.primaryFor === wanted.name;
  if (!isNeutral) {
    view.focusOpenFor = null;
    return;
  }
  const target = document.querySelector(
    `a[data-primary-for="${CSS.escape(wanted.name)}"][data-region="${wanted.region}"]`,
  );
  if (target !== null) {
    target.focus();
    view.focusOpenFor = null;
  }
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
  const row = name === null ? null : document.querySelector(`[data-instance="${CSS.escape(name)}"]`);
  (row ?? page.search).focus();
}

function announce(message) {
  page.announce.textContent = "";
  setTimeout(() => {
    page.announce.textContent = message;
  }, ANNOUNCE_DELAY_MS);
}

function announceResultSoon() {
  clearTimeout(announceTimer);
  announceTimer = setTimeout(() => {
    const instances = instancesOf(listingOf());
    const count = visibleInstances(instances, view, readAtOf(view.state)).length;
    announce(count === 0 ? "Aucune instance ne correspond" : `${count} instance${count > 1 ? "s" : ""} affichée${count > 1 ? "s" : ""}`);
  }, RESULT_ANNOUNCE_DELAY_MS);
}

async function copyText(text, doneMessage) {
  try {
    await navigator.clipboard.writeText(text);
    announce(doneMessage);
  } catch {
    announce("Copie impossible");
  }
}

function copyLog(text) {
  return copyText(text, "Journal copié");
}

const logHandlers = {
  onReread: () => {
    const name = view.log?.name;
    if (name !== undefined) {
      startLogRead(name, true);
    }
  },
  onCopy: copyLog,
};

function copyPath(path) {
  return copyText(path, "Chemin copié");
}

function focusMenuTrigger(name) {
  document.querySelector(`[data-menu-for="${CSS.escape(name)}"]`)?.focus();
}

function toggleMenu(name, shouldOpen) {
  const isOpen = view.openMenuName === name;
  if (isOpen && shouldOpen) {
    return;
  }
  view.openMenuName = isOpen ? null : name;
  forceRender();
  if (isOpen) {
    focusMenuTrigger(name);
    return;
  }
  document.querySelector("#action-menu [role=menuitem]")?.focus();
}

function closeMenu(name, shouldRefocus) {
  if (!shouldRefocus) {
    focusMenuTrigger(name);
  }
  view.openMenuName = null;
  forceRender();
  if (shouldRefocus) {
    focusMenuTrigger(name);
  }
}

function focusAfterResultClosed() {
  const name = view.result?.name;
  const target =
    document.querySelector(`[data-menu-for="${CSS.escape(name ?? "")}"]`) ??
    document.querySelector("#content");
  target?.focus();
}

function runMenuAction(instance, actionId) {
  view.openMenuName = null;
  if (actionId === REMOVE_ENTRY_ID) {
    forceRender();
    openRemoval(instance);
    return;
  }
  performAction(instance, actionId, "panel");
  focusMenuTrigger(instance.name);
}

const removalHandlers = { onConfirm: confirmRemoval, onReread: rereadRemoval };

function removalBlockedBy() {
  return removalBlockOf(view.removal.name, {
    isOffline: view.failure !== null,
    runningActions: view.state?.actions,
  });
}

function removalButtonFocus() {
  return document.activeElement?.closest?.("#removal-buttons") === null
    ? null
    : (document.activeElement?.dataset?.removalButton ?? null);
}

function syncRemovalDialog() {
  const removal = view.removal;
  if (removal === null) {
    return;
  }
  const blockedBy = removalBlockedBy();
  const signature = JSON.stringify([removal, blockedBy]);
  if (signature === view.removalSignature) {
    return;
  }
  view.removalSignature = signature;
  const focusedButton = removalButtonFocus();
  page.removalTitle.textContent = `Supprimer le worktree ${removal.name}`;
  page.removalBody.replaceChildren(...removalBodyOf(removal));
  page.removalButtons.replaceChildren(...removalButtonNodesOf(removal, blockedBy, removalHandlers));
  page.removalCancel.textContent = cancelLabelOf(removal);
  const status = removalStatusOf(removal, blockedBy);
  if (page.removalStatus.textContent !== status) {
    page.removalStatus.textContent = status;
  }
  if (focusedButton !== null) {
    const sameButton = page.removalButtons.querySelector(`[data-removal-button="${focusedButton}"]`);
    (sameButton ?? page.removalTitle).focus();
  }
}

function announceLoading(stamp) {
  page.removalStatus.textContent = "";
  setTimeout(() => {
    if (view.removal?.stamp === stamp && view.removal.stage === "loading") {
      page.removalStatus.textContent = removalStatusOf(view.removal, null);
    }
  }, ANNOUNCE_DELAY_MS);
}

function openRemoval(instance) {
  if (view.removal !== null || actionContextFor(instance.name).blockedBy !== null) {
    return;
  }
  removalCounter += 1;
  view.removal = { name: instance.name, stamp: removalCounter, stage: "loading", preview: null, notice: "", message: "", output: "", blockers: [] };
  view.removalSignature = "";
  syncRemovalDialog();
  page.removal.showModal();
  page.removalTitle.focus();
  announceLoading(view.removal.stamp);
  loadPreview(view.removal.stamp, "");
}

async function loadPreview(stamp, notice) {
  const name = view.removal.name;
  const outcome = await readRemoval((...args) => fetch(...args), name);
  if (view.removal?.stamp !== stamp) {
    return;
  }
  view.removal =
    outcome.kind === "ready"
      ? { ...view.removal, stage: "ready", preview: outcome.preview, notice }
      : { ...view.removal, stage: "error", message: outcome.message, output: outcome.output };
  syncRemovalDialog();
}

function restartPreview(notice) {
  removalCounter += 1;
  view.removal = { ...view.removal, stamp: removalCounter, stage: "loading", preview: null, notice: "", message: "", output: "" };
  syncRemovalDialog();
  loadPreview(view.removal.stamp, notice);
}

function rereadRemoval() {
  if (view.removal?.stage === "error") {
    restartPreview("");
  }
}

function closeRemoval() {
  const name = view.removal?.name;
  view.removal = null;
  if (page.removal.open) {
    page.removal.close();
  }
  if (name !== undefined) {
    (document.querySelector(`[data-menu-for="${CSS.escape(name)}"]`) ?? page.content).focus();
  }
}

async function confirmRemoval() {
  const removal = view.removal;
  if (removal === null || removal.stage !== "ready" || removalBlockedBy() !== null) {
    return;
  }
  const { name, stamp, preview } = removal;
  view.removal = { ...removal, stage: "removing" };
  setPendingAction(name, "Suppression…");
  ledger.markAction();
  view.result = null;
  forceRender();
  const outcome = await postRemoval((...args) => fetch(...args), name, preview);
  clearPendingAction(name);
  ledger.markAction();
  finishRemoval(stamp, name, outcome);
  forceRender();
  poller.refresh();
}

function finishRemoval(stamp, name, outcome) {
  const isOpen = view.removal?.stamp === stamp;
  if (outcome.kind === "removed") {
    view.removal = null;
    page.removal.close();
    if (selectionFromHash(location.hash) === name) {
      history.replaceState(null, "", location.pathname);
    }
    view.result = { kind: "success", message: outcome.message, output: outcome.output, name };
    announce(outcome.message);
    page.content.focus();
    return;
  }
  if (!isOpen) {
    view.result = { kind: "failure", message: outcome.message, output: bannerOutputOf(outcome), name };
    announce(view.result.message);
    return;
  }
  continueRemoval(outcome);
}

function bannerOutputOf(outcome) {
  if (outcome.kind === "refused") {
    return outcome.blockers.map(blockerSentence).join("\n");
  }
  return outcome.output ?? "";
}

function continueRemoval(outcome) {
  switch (outcome.kind) {
    case "changed":
      restartPreview(`${CHANGED_MESSAGE} Voici le nouvel aperçu.`);
      return;
    case "busy":
      view.removal = { ...view.removal, stage: "ready", notice: outcome.message };
      return;
    case "refused":
      view.removal = { ...view.removal, stage: "refused", blockers: outcome.blockers, message: outcome.message };
      return;
    case "unknown":
      view.removal = { ...view.removal, stage: "unknown" };
      return;
    default:
      view.removal = { ...view.removal, stage: "error", message: outcome.message, output: outcome.output };
  }
}

async function performAction(instance, actionId, region) {
  const name = instance.name;
  if (actionContextFor(name).blockedBy !== null) {
    return;
  }
  setPendingAction(name, ACTIONS[actionId].pending);
  announce(`${ACTIONS[actionId].pending} ${name}`);
  ledger.markAction();
  view.result = null;
  forceRender();
  const outcome = await postAction((...args) => fetch(...args), name, actionId);
  clearPendingAction(name);
  ledger.markAction();
  view.result = outcome.kind === "success" ? null : { ...outcome, name };
  if (outcome.kind === "success" && (actionId === "start" || actionId === "restart")) {
    view.focusOpenFor = { name, region };
  }
  forceRender();
  announce(outcome.output === "" ? outcome.message : `${outcome.message} : détail affiché`);
  poller.refresh();
}

function handleListClick(event) {
  const row = event.target.closest("[data-instance]");
  if (row === null) {
    return;
  }
  if (row.dataset.instance === selectionFromHash(location.hash)) {
    closePanel();
    return;
  }
  openPanel(row.dataset.instance);
}

function handleFilterClick(event) {
  const button = event.target.closest("[data-filter]");
  if (button === null) {
    return;
  }
  view.filterId = button.dataset.filter;
  forceRender();
  announceResultSoon();
}

function handleProjectClick(event) {
  const button = event.target.closest("[data-project]");
  if (button === null) {
    return;
  }
  view.project = button.dataset.project === "" ? null : button.dataset.project;
  if (pageFromHash(location.hash) === "services") {
    history.replaceState(null, "", location.pathname);
  }
  forceRender();
  announceResultSoon();
}

function handleKeydown(event) {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    page.search.focus();
    page.search.select();
    return;
  }
  const isFocusNeutral = document.activeElement === document.body;
  const isPanelOpen = !page.panel.hidden;
  if (event.key === "Escape" && isPanelOpen && (isFocusNeutral || page.panel.contains(document.activeElement))) {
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
  announceResultSoon();
});
page.refresh.addEventListener("click", () => poller.refresh());
page.resultClose.addEventListener("click", () => {
  focusAfterResultClosed();
  view.result = null;
  forceRender();
});
page.resultCopy.addEventListener("click", () => copyText(view.result?.output ?? "", "Détail copié"));
document.addEventListener("click", (event) => {
  if (view.openMenuName !== null && !event.target.closest(".menu-wrap")) {
    closeMenu(view.openMenuName, false);
  }
});
page.retry.addEventListener("click", () => poller.refresh());
page.removalCancel.addEventListener("click", closeRemoval);
page.removal.addEventListener("close", () => {
  if (view.removal !== null) {
    closeRemoval();
  }
});
document.addEventListener("keydown", handleKeydown);
window.addEventListener("hashchange", () => {
  forceRender();
  const titleId = pageFromHash(location.hash) === "services" ? SERVICES_TITLE_ID : "panel-title";
  (document.getElementById(titleId) ?? page.content).focus();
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
