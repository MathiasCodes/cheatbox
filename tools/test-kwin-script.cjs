// Run with: node --test tools/test-kwin-script.cjs
// Execute the embedded KWin script against a small workspace/D-Bus mock.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const template = readFileSync(path.join(__dirname, '../src/platform/linux/kwin_script.js'), 'utf8');

function script(initiallyActive = true) {
    const calls = [];
    const popup = {
        resourceClass: 'cheatbox', minimized: false,
        frameGeometry: { x: 0, y: 0, width: 200, height: 100 },
    };
    const previous = { resourceClass: 'editor' };
    const workspace = {
        activeWindow: initiallyActive ? popup : previous,
        windowList: () => [popup],
        cursorPos: { x: 400, y: 300 },
        activeScreen: {},
        currentDesktop: 1,
        clientArea: () => ({ x: 0, y: 0, width: 800, height: 600 }),
        windowAdded: { connect: () => {} },
    };
    let toggle;
    const context = {
        workspace,
        KWin: { PlacementArea: 0 },
        print: () => {},
        registerShortcut: (_name, _text, _keys, handler) => { toggle = handler; },
        callDBus: (...args) => {
            calls.push({
                method: args[3],
                context: args[4],
                reuseFocus: args[3] === 'Activate' ? args[5] : undefined,
                callback: typeof args.at(-1) === 'function' ? args.at(-1) : null,
                minimised: popup.minimized,
                active: workspace.activeWindow,
            });
        },
    };
    vm.runInNewContext(template.replace(/__([A-Z_]+)__/g, (_, key) =>
        JSON.stringify(key === 'APP_ID' ? 'cheatbox' : 'mock')), context);
    return { calls, popup, workspace, toggle: () => toggle() };
}

test('activation captures the prior window, then restores and focuses before D-Bus', () => {
    const app = script(false);
    app.popup.minimized = true;
    app.toggle();
    assert.equal(app.calls[0].method, 'Activate');
    assert.equal(app.calls[0].context, 'editor');
    assert.equal(app.calls[0].reuseFocus, false);
    assert.equal(app.calls[0].minimised, false);
    assert.equal(app.calls[0].active, app.popup);
});

test('hide waits for UI acknowledgement before minimising', () => {
    const app = script();
    app.toggle();
    assert.equal(app.calls[0].method, 'Hidden');
    assert.equal(app.popup.minimized, false);
    app.calls[0].callback(); // Only after the UI has handled Hidden.
    assert.equal(app.popup.minimized, true);
});

test('second toggle during pending hide shows and cancels stale minimisation', () => {
    const app = script();
    app.toggle();
    app.toggle();
    assert.deepEqual(app.calls.map(call => call.method), ['Hidden', 'Activate']);
    assert.equal(app.calls[1].reuseFocus, true);
    app.calls[0].callback();
    assert.equal(app.popup.minimized, false);
    app.toggle();
    assert.equal(app.calls[2].method, 'Hidden');
    app.calls[2].callback();
    assert.equal(app.popup.minimized, true);
    app.workspace.activeWindow = null;
    app.toggle();
    assert.equal(app.calls[3].reuseFocus, false);
});

test('missing D-Bus callback leaves the window shown and next toggle recovers', () => {
    const app = script();
    app.toggle();
    // A failed D-Bus call never invokes its callback.
    assert.equal(app.popup.minimized, false);
    app.toggle();
    assert.deepEqual(app.calls.map(call => call.method), ['Hidden', 'Activate']);
    assert.equal(app.popup.minimized, false);
});
