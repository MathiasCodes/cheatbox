// Cheatbox KWin script (Plasma 6), loaded by Cheatbox at start-up over D-Bus.
// The placeholders in capitals are replaced with string literals by Cheatbox.
//
// The shortcut shows the popup, or hides it while it is active. Cheatbox itself
// triggers the shortcut action over D-Bus (kglobalaccel invokeShortcut) for
// `cheatbox show` and `cheatbox toggle`, since a Wayland client cannot restore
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
// A pending hide counts as hidden even before KWin has minimised the window.
let hidePending = false;
// Invalidates an older hide acknowledgement if the popup is shown again.
let visibilityGeneration = 0;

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

// Captures the previously active window, then restores, places and activates
// the popup before notifying Cheatbox. It must not redraw while minimised.
function show(popup) {
    // Only a cancelled hide can keep keyboard focus without another focus event.
    const reuseFocus = hidePending;
    visibilityGeneration++;
    hidePending = false;
    const active = workspace.activeWindow;
    const resourceClass = active && active !== popup ? String(active.resourceClass) : "";
    popup.minimized = false;
    prepare(popup);
    placeUnderCursor(popup);
    workspace.activeWindow = popup;
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "Activate", resourceClass, reuseFocus);
}

function hide(popup) {
    const generation = ++visibilityGeneration;
    hidePending = true;
    // Cheatbox replies only after its UI thread has handled the hide and any
    // in-flight paint has finished. KWin calls back on a successful reply.
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "Hidden", function () {
        if (generation === visibilityGeneration) {
            hidePending = false;
            popup.minimized = true;
        }
    });
}

function toggle() {
    try {
        const popup = findPopup();
        if (!popup) {
            showPending = true;
            return;
        }
        if (hidePending) {
            // Also recovers on the next shortcut if the D-Bus hide call failed
            // (KWin does not call the callback for a D-Bus error).
            show(popup);
        } else if (workspace.activeWindow === popup) {
            hide(popup);
        } else {
            show(popup);
        }
    } catch (error) {
        log("toggle failed: " + error);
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
            show(window);
        } else {
            window.minimized = true;
        }
    } catch (error) {
        log("windowAdded failed: " + error);
    }
}

workspace.windowAdded.connect(windowAdded);
const existing = findPopup();
if (existing) {
    prepare(existing);
}
registerShortcut(SHORTCUT_NAME, SHORTCUT_TEXT, SHORTCUT_KEYS, toggle);
