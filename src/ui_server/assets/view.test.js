import assert from "node:assert/strict";
import { test } from "node:test";

import {
  elapsedMilliseconds,
  formatDuration,
  formatMemory,
  hashForSelection,
  safeLink,
  selectionFromHash,
  ticketDomain,
  ticketUrlOf,
} from "./view.js";

test("should link an https ticket", () => {
  assert.equal(safeLink("https://www.notion.so/page", "ticket"), "https://www.notion.so/page");
});

test("should render an http or javascript ticket as plain text", () => {
  assert.equal(safeLink("http://example.com/t/1", "ticket"), null);
  assert.equal(safeLink("javascript:alert(1)", "ticket"), null);
  assert.equal(safeLink("not a url", "ticket"), null);
  assert.equal(safeLink("https://user:secret@example.com/", "ticket"), null);
});

test("should link a localhost address and an instance host with a numeric port", () => {
  assert.notEqual(safeLink("http://localhost:3000", "local"), null);
  assert.notEqual(safeLink("http://app-feature.localhost:20100/", "local"), null);
});

test("should render an address outside localhost as plain text", () => {
  assert.equal(safeLink("http://example.com:3000", "local"), null);
  assert.equal(safeLink("http://localhost.evil.com:3000", "local"), null);
  assert.equal(safeLink("http://evil.com/.localhost:3000", "local"), null);
  assert.equal(safeLink("https://localhost:3000", "local"), null);
  assert.equal(safeLink("http://localhost", "local"), null);
  assert.equal(safeLink("http://a.b.localhost:3000", "local"), null);
});

test("should accept the tunneler scheme only for a tunneler link", () => {
  assert.notEqual(safeLink("tunneler://open?host=x", "tunneler"), null);
  assert.equal(safeLink("tunneler://open?host=x", "ticket"), null);
});

test("should give the domain of a ticket", () => {
  assert.equal(ticketDomain("https://www.notion.so/page"), "www.notion.so");
  assert.equal(ticketDomain("nope"), null);
});

test("should format durations in minutes, hours and days", () => {
  assert.equal(formatDuration(30 * 1000), "moins d'une minute");
  assert.equal(formatDuration(5 * 60 * 1000), "5 min");
  assert.equal(formatDuration(3 * 60 * 60 * 1000), "3 h");
  assert.equal(formatDuration(12 * 24 * 60 * 60 * 1000), "12 j");
});

test("should measure elapsed time against the read time and never go negative", () => {
  assert.equal(elapsedMilliseconds("2026-12-17T10:00:00Z", "2026-12-17T12:00:00Z"), 7200000);
  assert.equal(elapsedMilliseconds("2026-12-17T13:00:00Z", "2026-12-17T12:00:00Z"), 0);
  assert.equal(elapsedMilliseconds(null, "2026-12-17T12:00:00Z"), null);
});

test("should format memory in Mo or Go", () => {
  assert.equal(formatMemory(38_797_312), "37 Mo");
  assert.equal(formatMemory(1_610_612_736), "1,5 Go");
  assert.equal(formatMemory(null), "");
});

test("should keep the selected instance in the fragment", () => {
  assert.equal(selectionFromHash(hashForSelection("app-1")), "app-1");
  assert.equal(selectionFromHash("#other=1"), null);
  assert.equal(selectionFromHash("#instance=%E0%A4%A"), null);
});

test("should read the ticket link from the url of the ticket object", () => {
  assert.equal(ticketUrlOf({ ticket: { url: "https://app.notion.com/p/1", host: "app.notion.com" } }), "https://app.notion.com/p/1");
  assert.equal(ticketUrlOf({ ticket: null }), null);
  assert.equal(ticketUrlOf({ ticket: "https://app.notion.com/p/1" }), null);
  assert.equal(ticketUrlOf({}), null);
});
