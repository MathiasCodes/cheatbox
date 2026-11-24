// Run with: node --test tools/test-kwin-script.cjs
// Execute the embedded KWin script against a small workspace/D-Bus mock.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const template = readFileSync(path.join(__dirname, '../src/platform/linux/kwin_script.js'), 'utf8');

function script({ active = 'popup', mapped = true } = {}) {
    const calls = [];
    const pendingPrepare = [];
    const popup = {
        resourceClass: 'io.github.cheatbox.Cheatbox', minimized: active === 'hidden',
        frameGeometry: { x: 0, y: 0, width: 200, height: 100 },
    };
    const previous = { resourceClass: 'editor' };
    const workspace = {
        activeWindow: active === 'popup' ? popup : previous,
        windowList: () => mapped ? [popup] : [],
        cursorPos: { x: 400, y: 300 },
        activeScreen: {},
        currentDesktop: 1,
        clientArea: () => ({ x: 0, y: 0, width: 800, height: 600 }),
        windowAdded: { connect: handler => { workspace.addWindow = handler; } },
        windowActivated: { connect: handler => { workspace.activateWindow = handler; } },
    };
    const shortcuts = [];
    const context = {
        workspace,
        KWin: { PlacementArea: 0 },
        print: () => {},
        registerShortcut: (name, _text, _keys, handler) => { shortcuts.push({ name, handler }); },
        callDBus: (...args) => {
            const method = args[3];
            calls.push({
                method,
                context: args[4],
                serial: args[5],
                epoch: args[6],
                minimised: popup.minimized,
                active: workspace.activeWindow,
            });
            if (method === 'PrepareShow') pendingPrepare.push(args[4]);
        },
    };
    vm.runInNewContext(template.replace(/__([A-Z_]+)__/g, (_, key) =>
        JSON.stringify(key === 'APP_ID' ? 'io.github.cheatbox.Cheatbox' : 'mock')), context);
    assert.equal(shortcuts.length, 1, 'only one KDE shortcut is registered');
    return {
        calls, popup, workspace, shortcuts,
        show: () => shortcuts[0].handler(),
        prepare: (epoch, hidden) => pendingPrepare.shift()(epoch, hidden),
        prepareAt: (index, epoch, hidden) => pendingPrepare.splice(index, 1)[0](epoch, hidden),
        pendingPrepare: () => pendingPrepare.length,
    };
}

test('hidden popup shortcut waits for UI PrepareShow before restoring', () => {
    const app = script({ active: 'hidden' });
    app.show();
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow']);
    assert.equal(app.popup.minimized, true);
    app.prepare(4, true);
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow', 'PrepareShow']);
    assert.equal(app.popup.minimized, true);
    app.prepare(4, true);
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow', 'PrepareShow', 'PopupFocus', 'Activate']);
    assert.equal(app.calls[2].epoch, 4);
    assert.equal(app.calls[3].epoch, 4);
    assert.equal(app.calls[3].context, 'editor');
    assert.equal(app.popup.minimized, false);
});

test('active shortcut prepares first then preserves visible popup state', () => {
    const app = script();
    app.show();
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow']);
    app.prepare(2, false);
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow', 'PrepareShow']);
    app.prepare(2, false);
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow', 'PrepareShow', 'PopupFocus']);
    assert.equal(app.calls[2].context, true);
    assert.equal(app.calls[2].epoch, 2);
    app.show();
    app.prepare(2, false);
    app.prepare(2, false);
    assert.deepEqual(app.calls.map(call => call.method), [
        'PrepareShow', 'PrepareShow', 'PopupFocus',
        'PrepareShow', 'PrepareShow', 'PopupFocus',
    ]);
});

test('UI hidden state forces restore even while KWin believes popup active', () => {
    const app = script();
    app.show();
    app.prepare(9, true);
    app.prepare(9, true);
    assert.deepEqual(app.calls.map(call => call.method), ['PrepareShow', 'PrepareShow', 'PopupFocus', 'Activate']);
    assert.equal(app.calls[2].epoch, 9);
    assert.equal(app.popup.minimized, false);
});

test('background popup is activated after UI PrepareShow', () => {
    const app = script({ active: 'background' });
    app.workspace.activateWindow(app.workspace.activeWindow);
    app.show();
    app.prepare(3, true);
    app.prepare(3, true);
    assert.equal(app.calls.at(-1).method, 'Activate');
    assert.equal(app.calls.at(-1).context, 'editor');
    assert.equal(app.calls.at(-1).serial, app.calls.at(-2).serial);
    assert.equal(app.calls.at(-1).epoch, 3);
});

test('out-of-order PrepareShow replies do not regress epoch or overtake newest shortcut', () => {
    const app = script({ active: 'hidden' });
    app.show(); // request 1
    app.show(); // request 2 supersedes request 1
    assert.equal(app.pendingPrepare(), 2);

    app.prepareAt(1, 1, true); // Esc advanced the UI epoch; new request replies first.
    assert.equal(app.pendingPrepare(), 2);
    app.prepareAt(0, 0, false); // Late old reply is ignored.
    assert.equal(app.pendingPrepare(), 1);
    assert.equal(app.popup.minimized, true);
    app.prepare(1, true);
    assert.equal(app.calls.at(-1).method, 'Activate');
    assert.equal(app.calls.at(-1).epoch, 1);
});

test('PrepareShow reply spanning Esc is rejected; next fresh shortcut sees hidden epoch', () => {
    const app = script();
    app.show();
    app.prepare(0, false); // Initial snapshot.
    app.prepare(0, false); // Verify it; active popup is not reset.
    assert.equal(app.calls.at(-1).method, 'PopupFocus');

    app.show(); // Request starts in epoch 0.
    app.prepare(0, false); // Esc occurs before verification reply.
    app.prepare(1, true); // Epoch change invalidates this shortcut's old decision.
    assert.notEqual(app.calls.at(-1).method, 'Activate');

    app.show(); // Fresh request after Esc.
    app.prepare(1, true);
    app.prepare(1, true);
    assert.equal(app.calls.at(-1).method, 'Activate');
    assert.equal(app.calls.at(-1).epoch, 1);
});

test('first mapping honours a show requested before popup exists', () => {
    const app = script({ active: 'background', mapped: false });
    app.show();
    assert.equal(app.calls.length, 0);
    app.workspace.addWindow(app.popup);
    assert.equal(app.calls.at(-1).method, 'Activate');
    assert.equal(app.calls.at(-1).epoch, 0);
    assert.equal(app.popup.minimized, false);
});

test('first mapping without a show request stays hidden', () => {
    const app = script({ active: 'background', mapped: false });
    app.workspace.addWindow(app.popup);
    assert.equal(app.popup.minimized, true);
    assert.equal(app.calls.length, 0);
});
