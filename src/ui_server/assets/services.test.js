import assert from "node:assert/strict";
import { test } from "node:test";

import {
  BUILT_IMAGE_TEXT,
  COMMON_MAILBOX_TEXT,
  NOT_READ_TEXT,
  familyLabelOf,
  imageTextOf,
  ownServiceGroupsOf,
  runningServerCount,
  serverStatusOf,
  sharedServersOf,
} from "./services.js";
import { UNKNOWN_TEXT, pageFromHash } from "./view.js";

const READ_AT = "2026-12-17T12:00:00Z";

const CONTRACT_LISTING = {
  shared: [
    {
      name: "devslot-postgres-18",
      image: "postgres:18",
      family: "postgres",
      state: "running",
      memory_bytes: 52428800,
      ports: [{ port: 20000, target: 5432 }],
    },
    {
      name: "devslot-mailpit-v1-28",
      image: "axllent/mailpit:v1.28",
      family: "mailpit",
      state: "running",
      memory_bytes: 20971520,
      ports: [
        { port: 20001, target: 1025 },
        { port: 20002, target: 8025, url: "http://localhost:20002" },
      ],
    },
    {
      name: "devslot-redis-8",
      image: "redis:8",
      family: "redis",
      state: "stopped",
      memory_bytes: null,
      ports: [{ port: 20003, target: 6379 }],
    },
  ],
  instances: [
    {
      name: "my-links-feat-auth-3f2a",
      app: { state: "running", since: "2026-12-17T10:00:00Z" },
      tunneler: { command: "tunneler devslot vega x", url: "tunneler://ds/vega/3f2a" },
      ports: [
        { var: "PORT", port: 20050, kind: "web", url: "http://my-links-feat-auth-3f2a.localhost:20050" },
        {
          var: "DB_PORT",
          port: 20000,
          kind: "service",
          service: "postgres",
          target: 5432,
          shared: { server: "devslot-postgres-18", database: "my_links_feat_auth_3f2a", test_database: "my_links_feat_auth_3f2a_test" },
        },
        {
          var: "REDIS_PORT",
          port: 20003,
          kind: "service",
          service: "redis",
          target: 6379,
          shared: { server: "devslot-redis-8", redis_db: 3 },
        },
        { var: "SMTP_PORT", port: 20001, kind: "service", service: "mailpit", target: 1025, shared: { server: "devslot-mailpit-v1-28" } },
        {
          var: "MAILPIT_UI_PORT",
          port: 20002,
          kind: "service",
          service: "mailpit",
          target: 8025,
          url: "http://localhost:20002",
          shared: { server: "devslot-mailpit-v1-28" },
        },
      ],
      services: [],
    },
    {
      name: "other-main",
      app: { state: "stopped", since: null },
      ports: [
        { var: "DB_PORT", port: 20000, kind: "service", service: "postgres", target: 5432, shared: { server: "devslot-postgres-18", database: "other_main" } },
      ],
    },
  ],
};

function serverNamed(name) {
  return sharedServersOf(CONTRACT_LISTING, READ_AT).find((server) => server.name === name);
}

test("should join the instances that use each shared server by server name", () => {
  const postgres = serverNamed("devslot-postgres-18");

  assert.deepEqual(
    postgres.users.map((user) => [user.instance, user.details]),
    [
      ["my-links-feat-auth-3f2a", "base my_links_feat_auth_3f2a, base de test my_links_feat_auth_3f2a_test"],
      ["other-main", "base other_main"],
    ],
  );
});

test("should show the common mailbox once for an instance that holds two mailpit ports", () => {
  const mailpit = serverNamed("devslot-mailpit-v1-28");

  assert.equal(mailpit.users.length, 1);
  assert.equal(mailpit.users[0].details, COMMON_MAILBOX_TEXT);
});

test("should offer Ouvrir on port 20002 only for mailpit", () => {
  const mailpit = serverNamed("devslot-mailpit-v1-28");
  const postgres = serverNamed("devslot-postgres-18");

  assert.deepEqual(
    mailpit.ports.map((port) => [port.port, port.href]),
    [
      [20001, null],
      [20002, "http://localhost:20002/"],
    ],
  );
  assert.equal(postgres.ports[0].href, null);
});

test("should show the REDIS_DB of an instance for a redis server", () => {
  assert.equal(serverNamed("devslot-redis-8").users[0].details, "REDIS_DB 3");
});

test("should give the app state and the tunneler link of a user", () => {
  const [first, second] = serverNamed("devslot-postgres-18").users;

  assert.equal(first.appStatus.label, "En marche · depuis 2 h");
  assert.equal(first.tunnelerUrl, "tunneler://ds/vega/3f2a");
  assert.equal(second.tunnelerUrl, null);
});

test("should keep a server nobody uses and count the running ones", () => {
  const listing = { shared: [{ name: "devslot-postgres-17", family: "postgres", state: "running", ports: [] }], instances: [] };

  assert.deepEqual(sharedServersOf(listing, READ_AT)[0].users, []);
  assert.equal(runningServerCount(CONTRACT_LISTING), 2);
  assert.equal(runningServerCount(listing), 1);
});

test("should show only own services when shared is empty or missing", () => {
  assert.deepEqual(sharedServersOf({ shared: [], instances: [] }, READ_AT), []);
  assert.deepEqual(sharedServersOf({ instances: [] }, READ_AT), []);
  assert.equal(runningServerCount({ shared: [] }), 0);
});

test("should say services are not read yet when the key is absent", () => {
  const [group] = ownServiceGroupsOf({ instances: [{ name: "a", ports: [] }] });

  assert.equal(group.services, null);
  assert.match(NOT_READ_TEXT, /prochain ds up/);
});

test("should show a built service without image as built by the project", () => {
  assert.equal(imageTextOf({ name: "api", image: null, build: true }), BUILT_IMAGE_TEXT);
  assert.equal(imageTextOf({ name: "api", image: null, build: false }), UNKNOWN_TEXT);
  assert.equal(imageTextOf({ name: "db", image: "postgres:18", build: false }), "postgres:18");
});

test("should list own services with image, state and published ports", () => {
  const listing = {
    instances: [
      {
        name: "a",
        ports: [
          { var: "MAIL_UI", port: 20053, kind: "service", service: "mailpit", target: 8025, url: "http://localhost:20053" },
          { var: "DB_PORT", port: 20052, kind: "service", service: "postgres", target: 5432 },
        ],
        services: [
          { name: "postgres", image: "postgres:18", build: false, running: true },
          { name: "mailpit", image: "axllent/mailpit:v1.28", build: false, running: false },
          { name: "worker", image: null, build: true, running: null },
        ],
      },
    ],
  };

  const [group] = ownServiceGroupsOf(listing);

  assert.deepEqual(
    group.services.map((service) => [service.name, service.imageText, service.status.label, service.ports.length]),
    [
      ["postgres", "postgres:18", "En marche", 1],
      ["mailpit", "axllent/mailpit:v1.28", "Arrêté", 1],
      ["worker", BUILT_IMAGE_TEXT, UNKNOWN_TEXT, 0],
    ],
  );
  assert.equal(group.services[1].ports[0].href, "http://localhost:20053/");
});

test("should render an unknown family and an unknown or null state as unknown", () => {
  assert.equal(familyLabelOf("mysql"), UNKNOWN_TEXT);
  assert.equal(familyLabelOf("constructor"), UNKNOWN_TEXT);
  assert.equal(familyLabelOf(undefined), UNKNOWN_TEXT);
  assert.equal(serverStatusOf(null).label, UNKNOWN_TEXT);
  assert.equal(serverStatusOf("paused").label, UNKNOWN_TEXT);
  assert.equal(serverStatusOf("missing").kind, "failed");
});

test("should not link an open address outside localhost", () => {
  const listing = {
    shared: [{ name: "s", family: "mailpit", state: "running", ports: [{ port: 1, target: 8025, url: "https://evil.example/" }] }],
    instances: [],
  };

  assert.equal(sharedServersOf(listing, READ_AT)[0].ports[0].href, null);
});

test("should treat the services hash as the services page and anything else as instances", () => {
  assert.equal(pageFromHash("#services"), "services");
  assert.equal(pageFromHash("#instance=a"), "instances");
  assert.equal(pageFromHash(""), "instances");
});
