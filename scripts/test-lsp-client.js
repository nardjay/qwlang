// Smoke-test the real extension client against the real `qw lsp` server,
// using a minimal stub of the VS Code API. Run: node test-client.js
const path = require('path');
const Module = require('module');

// Test the extension source in this repo by default, so the test never pins a stale
// installed build. Pass a directory as argv[2] to test an installed copy instead.
const EXT_DIR = process.argv[2] || path.join(__dirname, '..', 'editors', 'vscode');

// ---------- vscode API stub ----------
const listeners = { open: [], close: [], change: [], editor: [] };
const registered = { hover: null, completion: null, commands: {}, terminals: [] };
const diagStore = new Map();

const vscode = {
    StatusBarItem: class {},
    StatusBarAlignment: { Left: 1, Right: 2 },
    DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
    CompletionItemKind: { Function: 3, Field: 5, Variable: 6, Keyword: 14, Struct: 22, Text: 0 },
    Range: class { constructor(a, b, c, d) { this.start = { line: a, character: b }; this.end = { line: c, character: d }; } },
    Diagnostic: class { constructor(range, message, severity) { this.range = range; this.message = message; this.severity = severity; } },
    CompletionItem: class { constructor(label, kind) { this.label = label; this.kind = kind; } },
    MarkdownString: class { constructor(value) { this.value = value; } },
    Hover: class { constructor(contents) { this.contents = contents; } },
    Uri: {
        parse: (s) => ({ toString: () => s, scheme: 'file' }),
        file: (s) => ({ toString: () => 'file:///' + String(s).replace(/\\/g, '/').replace(/^([A-Za-z]:)/, ''), fsPath: s }),
    },
    window: {
        activeTextEditor: null,
        createOutputChannel: () => ({ lines: [], appendLine(l) { this.lines.push(l); }, show() {} }),
        createStatusBarItem: () => ({ text: '', tooltip: '', command: '', show() {} }),
        createTerminal: (o) => { const t = { name: o && o.name, sent: [], show() {}, sendText(s) { this.sent.push(s); } }; registered.terminals.push(t); return t; },
        showWarningMessage: (m) => console.log('  [warn]', m),
        showInformationMessage: (m) => console.log('  [info]', m),
        onDidChangeActiveTextEditor: (fn) => listeners.editor.push(fn),
    },
    workspace: {
        rootPath: undefined,
        textDocuments: [],
        getConfiguration: () => ({ get: (k) => ({ compilerPath: process.env.QW_EXE || 'qw', strictByDefault: true, hover: true, completion: true })[k] }),
        onDidOpenTextDocument: (fn) => listeners.open.push(fn),
        onDidCloseTextDocument: (fn) => listeners.close.push(fn),
        onDidChangeTextDocument: (fn) => listeners.change.push(fn),
    },
    languages: {
        createDiagnosticCollection: (name) => ({
            name,
            set: (uri, items) => diagStore.set(uri.toString(), items),
            delete: (uri) => diagStore.delete(uri.toString()),
            clear: () => diagStore.clear(),
        }),
        registerHoverProvider: (sel, provider) => { registered.hover = provider; return { dispose() {} }; },
        registerCompletionItemProvider: (sel, provider) => { registered.completion = provider; return { dispose() {} }; },
    },
    commands: {
        registerCommand: (id, fn) => { registered.commands[id] = fn; return { dispose() {} }; },
    },
};

const origLoad = Module._load;
Module._load = function (request, parent, isMain) {
    if (request === 'vscode') return vscode;
    return origLoad.apply(this, arguments);
};

// ---------- drive the extension ----------
const ext = require(path.join(EXT_DIR, 'client', 'extension.js'));
const context = { subscriptions: [] };
ext.activate(context);

const file = 'C:\\Users\\Public\\qwfix\\client-test.qw';
const badUri = 'file:///C:/Users/Public/qwfix/client-test.qw';
const badText = 'var total = 0\nfn area(w: int, h: int) -> int\n    return w * h\nend\nvar box = area(2, 3)\nsay nope\n';
const doc = {
    uri: { toString: () => badUri },
    fileName: file,
    languageId: 'qw',
    version: 1,
    isUntitled: false,
    getText: () => badText,
};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failures = 0;
function check(label, ok, extra) {
    console.log((ok ? '  PASS  ' : '  FAIL  ') + label + (ok || !extra ? '' : '\n        ' + String(extra).replace(/\n/g, '\n        ')));
    if (!ok) failures++;
}

(async () => {
    await sleep(1500);
    listeners.open.forEach((fn) => fn(doc));
    await sleep(1200);

    const diags = diagStore.get(badUri) || [];
    check('diagnostics published for the bad line', diags.length === 1, JSON.stringify(diags));
    check('diagnostic message is the checker text', /Undefined variable: nope/.test(diags[0] && diags[0].message || ''), diags[0] && diags[0].message);
    check('diagnostic is on line 5 (0-based)', diags[0] && diags[0].range.start.line === 5, JSON.stringify(diags[0] && diags[0].range));
    check('diagnostic severity is Error', diags[0] && diags[0].severity === vscode.DiagnosticSeverity.Error);

    const hov = await registered.hover.provideHover(doc, { line: 4, character: 5 });
    check('hover on `box` reports inferred type', hov && /var box: int/.test(hov.contents.value), hov && hov.contents.value);
    const hov2 = await registered.hover.provideHover(doc, { line: 1, character: 4 });
    check('hover on `area` reports the signature', hov2 && /fn area\(int, int\) -> int/.test(hov2.contents.value), hov2 && hov2.contents.value);

    const items = await registered.completion.provideCompletionItems(doc, { line: 5, character: 0 });
    const labels = items.map((i) => i.label);
    check('completion includes user fn + builtin + keyword', labels.includes('area') && labels.includes('http_get') && labels.includes('struct'), labels.slice(0, 12).join(','));

    // struct field completion after a dot, typed incrementally like a real edit:
    // `u` parses fine and fills the table, then the half-typed `u.` does not.
    const baseText = 'struct User\n    age: int\n    name: str\nend\nvar u = User { age: 1, name: "x" }\n';
    const doc2 = Object.assign({}, doc, {
        getText: () => baseText + 'u',
        version: 2,
    });
    listeners.change.forEach((fn) => fn({ document: doc2 }));
    await sleep(700);
    const doc3 = Object.assign({}, doc2, { getText: () => baseText + 'u.\n', version: 3 });
    listeners.change.forEach((fn) => fn({ document: doc3 }));
    await sleep(700);
    const fields = await registered.completion.provideCompletionItems(doc3, { line: 5, character: 2 });
    const fl = fields.map((i) => i.label);
    check('field completion after `u.`', fl.includes('age') && fl.includes('name'), fl.join(','));

    // commands
    vscode.window.activeTextEditor = { document: doc };
    registered.commands['qw.runActiveFile']();
    const term = registered.terminals[registered.terminals.length - 1];
    check('run command sends `qw run ...` with no typing flag (strict is the default)', term && /qw(\.exe)?[" ]+ run "client-test\.qw"$/.test(term.sent[0] || ''), term && term.sent[0]);

    console.log(failures ? '\n' + failures + ' FAILURE(S)' : '\nall client checks passed');
    registered.commands['qw.restartServer'];
    process.exit(failures ? 1 : 0);
})();
