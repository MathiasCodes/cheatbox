// Cheatbox KWin script (Plasma 6), loaded by Cheatbox at start-up over D-Bus.
// The placeholders in capitals are replaced with string literals by Cheatbox.
//
// The shortcut shows the popup (and never hides an active popup). Cheatbox itself
// triggers the shortcut action over D-Bus (kglobalaccel invokeShortcut) for
// `cheatbox show`, since a Wayland client cannot restore
// or activate its own window.

const SERVICE = __SERVICE__;
const OBJECT_PATH = __OBJECT_PATH__;
const INTERFACE = __INTERFACE__;
const APP_ID = __APP_ID__;
const SHORTCUT_NAME = __SHORTCUT_NAME__;
const SHORTCUT_TEXT = __SHORTCUT_TEXT__;
const SHORTCUT_KEYS = __SHORTCUT_KEYS__;

// Set when the popup is to be shown before its window exists.
let showPending = false;
// Delayed D-Bus messages must not revert a newer KWin focus decision.
let focusSerial = 0;
let currentEpoch = 0;

function log(message) {
    print("cheatbox: " + message);
}

// Only the popup is managed; the edit window has another resource class.
function isPopup(window) {
    return window !== null && window !== undefined
        && String(window.resourceClass) === APP_ID;
}

function findPopup() {
    const windows = workspace.windowList();
    for (let i = 0; i < windows.length; i++) {
        if (isPopup(windows[i])) {
            return windows[i];
        }
    }
    return null;
}

// Keeps the popup above other windows and out of the task bar and the switchers.
function prepare(window) {
    window.keepAbove = true;
    window.skipTaskbar = true;
    window.skipSwitcher = true;
    window.skipPager = true;
}

// Centres the window on the mouse cursor, kept inside the work area of the
// cursor's screen, so that "focus follows mouse" does not move the focus away.
function placeUnderCursor(window) {
    const cursor = workspace.cursorPos;
    const screen = typeof workspace.screenAt === "function"
        ? workspace.screenAt(cursor)
        : workspace.activeScreen;
    const area = workspace.clientArea(KWin.PlacementArea, screen || workspace.activeScreen,
        workspace.currentDesktop);
    const geometry = window.frameGeometry;
    let x = Math.round(cursor.x - geometry.width / 2);
    let y = Math.round(cursor.y - geometry.height / 2);
    x = Math.max(area.x, Math.min(x, area.x + area.width - geometry.width));
    y = Math.max(area.y, Math.min(y, area.y + area.height - geometry.height));
    window.frameGeometry = { x: x, y: y, width: geometry.width, height: geometry.height };
}

function reportFocus(active, epoch) {
    const serial = ++focusSerial;
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "PopupFocus", active, serial, epoch);
    return serial;
}

// Captures the previously active window, then restores, places and activates
// the popup before notifying Cheatbox. It must not redraw while minimised.
function show(popup, epoch) {
    const active = workspace.activeWindow;
    const other = active && active !== popup;
    const resourceClass = other ? String(active.resourceClass) : "";
    const caption = other ? String(active.caption) : "";
    popup.minimized = false;
    prepare(popup);
    placeUnderCursor(popup);
    workspace.activeWindow = popup;
    const serial = reportFocus(true, epoch);
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "Activate", resourceClass, caption, serial, epoch);
}

// Only the newest shortcut may complete a pending prepare, and a snapshot must
// be confirmed by a second UI-loop round trip before acting on it.
let prepareSerial = 0;

function prepareShow(popup, request, expectedEpoch = null) {
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "PrepareShow", function (epoch, hidden) {
        try {
            if (request !== prepareSerial || !Number.isInteger(epoch)) {
                return;
            }
            if (expectedEpoch === null) {
                if (epoch < currentEpoch) {
                    return;
                }
                prepareShow(popup, request, epoch);
                return;
            }
            // A hide between the two UI snapshots invalidates this shortcut.
            if (epoch !== expectedEpoch || epoch < currentEpoch) {
                return;
            }
            currentEpoch = Math.max(currentEpoch, epoch);
            if (hidden || workspace.activeWindow !== popup || popup.minimized) {
                show(popup, epoch);
            } else {
                // Active shortcut: cancel stale focus-loss only; preserve search/context.
                reportFocus(true, epoch);
            }
        } catch (error) {
            log("show callback failed: " + error);
        }
    });
}

function showShortcut() {
    try {
        const popup = findPopup();
        if (!popup) {
            showPending = true;
            return;
        }
        prepareShow(popup, ++prepareSerial);
    } catch (error) {
        log("show failed: " + error);
    }
}

// The popup is usually mapped only after the script has been loaded. It starts
// minimised, unless it was asked for before it existed.
function windowAdded(window) {
    try {
        if (!isPopup(window)) {
            return;
        }
        prepare(window);
        if (showPending) {
            showPending = false;
            show(window, currentEpoch);
        } else {
            window.minimized = true;
        }
    } catch (error) {
        log("windowAdded failed: " + error);
    }
}

workspace.windowAdded.connect(windowAdded);
workspace.windowActivated.connect(function (window) {
    reportFocus(isPopup(window) && !window.minimized, currentEpoch);
});
const existing = findPopup();
if (existing) {
    prepare(existing);
}
registerShortcut(SHORTCUT_NAME, SHORTCUT_TEXT, SHORTCUT_KEYS, showShortcut);
