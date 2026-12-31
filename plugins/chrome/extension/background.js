// SPDX-FileCopyrightText: 2026 Arinn contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

// Arinn browser bridge (spec §7.1, ADR-0048/0050, proposed ADR-0141).
// Permissions: tabs, nativeMessaging, and session-only authorization storage. It never reads page content. It sends the complete
// tab state to arinn-chrome-host and executes the host's commands; it never
// replays a command after a reconnect.
//
// Every browser activity Arinn opens is its own fullscreen popup window
// (ADR-0050). Managed windows are recognised by their type, so the rules
// survive a service worker restart without storing ordinary browsing data.
// Temporary authorization separately retains only opaque session handles and a
// fail-closed recovery flag; it never persists URLs, titles, codes or tokens.
"use strict";
if (typeof importScripts === "function") importScripts("authorization.js");

const HOST = "org.arinn.chrome_host";
const MANAGED = "popup";
const BACKOFF = [1, 2, 4, 8, 16, 30];
const DEBOUNCE_MS = 150;

let port = null;
let attempt = 0;
let reconnectTimer = null;
let snapshotTimer = null;
let snapshotFailures = 0;
let nextRead = 0;
let publishedRead = 0;

function connect() {
    reconnectTimer = null;
    try {
        port = chrome.runtime.connectNative(HOST);
    } catch (_) {
        port = null;
        scheduleReconnect();
        return;
    }
    const attached = port;
    snapshotFailures = 0;
    port.onMessage.addListener(message => onCommand(message, attached));
    port.onDisconnect.addListener(() => {
        if (typeof ArinnAuthorization !== "undefined") ArinnAuthorization.disconnect(attached);
        // Reading lastError marks it handled; its text is not needed.
        void chrome.runtime.lastError;
        if (attached !== port) return;
        port = null;
        clearTimeout(snapshotTimer);
        snapshotTimer = null;
        scheduleReconnect();
    });
    sendSnapshot();
}

function scheduleReconnect() {
    if (reconnectTimer !== null) return;
    const base = BACKOFF[Math.min(attempt, BACKOFF.length - 1)] * 1000;
    attempt += 1;
    // Up to 20% jitter, never above the 30 s cap.
    const delay = Math.min(30000, base + Math.floor(Math.random() * base * 0.2));
    reconnectTimer = setTimeout(connect, delay);
}

function post(message) {
    if (!port) return false;
    try {
        port.postMessage(message);
        return true;
    } catch (_) {
        return false;
    }
}

async function sendSnapshot() {
    snapshotTimer = null;
    const attached = port;
    if (!attached) return;
    const read = ++nextRead;
    try {
        if (typeof ArinnAuthorization !== "undefined") await ArinnAuthorization.ready();
        if (attached !== port || read <= publishedRead) return;
        if (await collectSnapshot(attached, read)) return;
    } catch (_) {
        // A rejected authorization or window read may contain private data.
    }
    // Retry only the read. A pending event already schedules a fresh read,
    // and a replaced port or a newer delivered snapshot supersedes this one.
    if (attached !== port || read <= publishedRead || snapshotTimer !== null) return;
    const delay = BACKOFF[Math.min(snapshotFailures, BACKOFF.length - 1)] * 1000;
    snapshotFailures += 1;
    snapshotTimer = setTimeout(sendSnapshot, delay);
}

async function collectSnapshot(attached, read) {
    const windows = await chrome.windows.getAll({ populate: true, windowTypes: ["normal", MANAGED] });
    // Slow reads can finish out of order. A newer pending read must not
    // starve updates while tab events keep arriving.
    if (attached !== port || read <= publishedRead) return true;
    const state = { type: "snapshot", windows: [], tabs: [] };
    for (const window of windows) {
        if (window.incognito || (typeof ArinnAuthorization !== "undefined" && ArinnAuthorization.owns(window))) continue;
        state.windows.push({ id: window.id, focused: !!window.focused });
        for (const tab of window.tabs || []) {
            if (tab.incognito || typeof tab.id !== "number" || tab.id < 0 || (typeof ArinnAuthorization !== "undefined" && ArinnAuthorization.ownsTab(tab))) continue;
            const display = typeof ArinnAuthorization !== "undefined" ? ArinnAuthorization.redact(tab) : {title: tab.title || "", url: tab.url || tab.pendingUrl || ""};
            state.tabs.push({
                id: tab.id,
                windowId: window.id,
                title: display.title,
                url: display.url,
                active: !!tab.active,
                audible: !!tab.audible,
            });
        }
    }
    // A successful exchange resets the reconnect backoff.
    if (!post(state)) return false;
    publishedRead = read;
    snapshotFailures = 0;
    attempt = 0;
    return true;
}

function scheduleSnapshot() {
    if (!port || snapshotTimer !== null) return;
    snapshotTimer = setTimeout(sendSnapshot, DEBOUNCE_MS);
}

function origin(url) {
    try {
        const parsed = new URL(url);
        return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed.origin : "";
    } catch (_) {
        return "";
    }
}

// A tab opened from a managed window (a target=_blank link) becomes its own
// managed window. Chrome puts such tabs into a normal window.
async function adoptOpened(tab) {
    if (typeof ArinnAuthorization !== "undefined" && await ArinnAuthorization.adoptOpened(tab)) return;
    if (tab.incognito || typeof tab.openerTabId !== "number") return;
    try {
        const opener = await chrome.tabs.get(tab.openerTabId);
        if ((await chrome.windows.get(opener.windowId)).type !== MANAGED) return;
        const own = await chrome.windows.get(tab.windowId, { populate: true });
        if (own.type === MANAGED && (own.tabs || []).length === 1) return;
        const window = await chrome.windows.create({ tabId: tab.id, type: MANAGED, focused: true });
        await chrome.windows.update(window.id, { state: "fullscreen" });
    } catch (_) {
        // The tab or its opener is already gone.
    }
}

// A managed window that leaves fullscreen (Esc, F11) returns to it. A
// minimised window is left alone.
async function keepFullscreen(window) {
    if (typeof ArinnAuthorization !== "undefined" && ArinnAuthorization.owns(window)) return;
    if (window.type !== MANAGED || window.incognito) return;
    if (window.state === "fullscreen" || window.state === "minimized") return;
    try {
        await chrome.windows.update(window.id, { state: "fullscreen" });
    } catch (_) {
        // The window is already gone.
    }
}

function errorCode(error) {
    const text = String(error && error.message || error || "");
    return /no tab|no window|not found/i.test(text) ? "NotFound" : "Unavailable";
}

async function openManaged(command) {
    const target = /^https?:\/\//i.test(command.url) ? origin(command.url) : "";
    if (!target) throw new Error("InvalidArgument");
    const auth = typeof ArinnAuthorization === "undefined" ? null : ArinnAuthorization;
    if (auth && !await auth.ready()) throw new Error("Unavailable");
    const matches = tab => tab.active && !tab.incognito && !auth?.ownsTab(tab)
        && origin(tab.url || tab.pendingUrl || "") === target;
    const windows = await chrome.windows.getAll({ populate: true, windowTypes: [MANAGED] });
    for (const window of windows) {
        if (window.incognito || auth?.owns(window)) continue;
        const tab = (window.tabs || []).find(matches);
        if (!tab) continue;
        if (command.action === "navigate") {
            // The active tab can move or change origin during discovery.
            if (!Number.isInteger(tab.id) || tab.id < 0) throw new Error("Unavailable");
            const current = await chrome.tabs.get(tab.id);
            if (current.windowId !== window.id || !matches(current)) throw new Error("Unavailable");
            const updated = await chrome.tabs.update(tab.id, { url: command.url, active: true });
            if (updated?.windowId !== window.id) throw new Error("Unavailable");
        }
        await chrome.windows.update(window.id, { focused: true, state: "fullscreen" });
        return { windowId: window.id, created: false };
    }
    const created = await chrome.windows.create({ url: command.url, type: MANAGED, focused: true });
    await chrome.windows.update(created.id, { focused: true, state: "fullscreen" });
    return { windowId: created.id, created: true };
}

async function execute(command) {
    if (command.action === "activate") {
        const tab = await chrome.tabs.update(command.tabId, { active: true });
        await chrome.windows.update(tab.windowId, { focused: true });
    } else if (command.action === "close") {
        await chrome.tabs.remove(command.tabId);
    } else if (command.action === "open" || command.action === "navigate") {
        return openManaged(command);
    } else {
        throw new Error("InvalidArgument");
    }
}

async function onCommand(message, attached = port) {
    if (!message || message.type !== "command" || typeof message.serial !== "number") return;
    let error = "";
    let target = { windowId: -1, created: false };
    try {
        target = ["openTemporary", "closeTemporary"].includes(message.action)
            ? await ArinnAuthorization.execute(message, attached) : await execute(message) || target;
    } catch (e) {
        error = String(e && e.message) === "InvalidArgument" ? "InvalidArgument" : errorCode(e);
    }
    if (attached !== port) return;
    post({ type: "result", serial: message.serial, error, ...target });
    scheduleSnapshot();
}

for (const event of [
    chrome.tabs.onCreated, chrome.tabs.onRemoved, chrome.tabs.onUpdated,
    chrome.tabs.onActivated, chrome.tabs.onMoved, chrome.tabs.onAttached,
    chrome.tabs.onDetached, chrome.tabs.onReplaced,
    chrome.windows.onCreated, chrome.windows.onRemoved, chrome.windows.onFocusChanged,
]) {
    event.addListener(scheduleSnapshot);
}
chrome.tabs.onCreated.addListener(adoptOpened);
chrome.windows.onBoundsChanged.addListener(keepFullscreen);
chrome.runtime.onStartup.addListener(() => { if (!port && reconnectTimer === null) connect(); });
connect();
