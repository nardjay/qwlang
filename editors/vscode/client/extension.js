// QW language client for VS Code. No dependencies: it speaks LSP over the
// child process pipes itself, so the extension works offline and installs with
// a single folder copy.
const vscode = require('vscode');
const cp = require('child_process');
const path = require('path');

let server = null;
let diagnostics = null;
let status = null;
let out = null;

function config() {
    const c = vscode.workspace.getConfiguration('qw');
    return {
        compilerPath: c.get('compilerPath') || 'qw',
        strict: c.get('strictByDefault') !== false,
        hover: c.get('hover') !== false,
        completion: c.get('completion') !== false,
    };
}

function uriOf(doc) {
    return doc.uri.toString(true);
}

class QwServer {
    constructor(cfg) {
        this.cfg = cfg;
        this.seq = 0;
        this.pending = new Map();
        this.buffer = Buffer.alloc(0);
        this.stopped = false;
        const [cmd, ...rest] = splitCommand(cfg.compilerPath);
        this.proc = cp.spawn(cmd, ['lsp'], { windowsHide: true });
        this.proc.on('error', (e) => {
            out.appendLine('failed to start qw lsp: ' + e.message);
            this.status('error');
        });
        this.proc.on('exit', (code) => {
            if (!this.stopped) {
                out.appendLine('qw lsp exited with code ' + code);
                this.status('stopped');
            }
        });
        this.proc.stdout.on('data', (chunk) => this.onData(chunk));
        this.proc.stderr.on('data', (chunk) =>
            out.appendLine('[stderr] ' + chunk.toString().trimEnd())
        );
    }

    status(state) {
        if (status) {
            status.text = '$(circuit-switch-on) QW ' + (state === 'ready' ? '· LSP on' : '· ' + state);
            status.tooltip = 'QW language server (' + this.cfg.compilerPath + ') — ' + state;
        }
    }

    onData(chunk) {
        this.buffer = Buffer.concat([this.buffer, chunk]);
        for (;;) {
            const head = this.buffer.indexOf('\r\n\r\n');
            if (head < 0) return;
            const headers = this.buffer.slice(0, head).toString('ascii');
            const m = /Content-Length:\s*(\d+)/i.exec(headers);
            if (!m) {
                this.buffer = this.buffer.slice(head + 4);
                continue;
            }
            const len = parseInt(m[1], 10);
            if (this.buffer.length < head + 4 + len) return;
            const body = this.buffer.slice(head + 4, head + 4 + len).toString('utf8');
            this.buffer = this.buffer.slice(head + 4 + len);
            this.dispatch(JSON.parse(body));
        }
    }

    dispatch(msg) {
        if (msg.id !== undefined && this.pending.has(msg.id)) {
            const { resolve, reject } = this.pending.get(msg.id);
            this.pending.delete(msg.id);
            if (msg.error) reject(new Error(msg.error.message || 'lsp error'));
            else resolve(msg.result);
            return;
        }
        if (msg.method === 'textDocument/publishDiagnostics') {
            this.publish(msg.params);
        }
    }

    publish(params) {
        const uri = vscode.Uri.parse(params.uri);
        const items = (params.diagnostics || []).map((d) => {
            const range = new vscode.Range(
                d.range.start.line, d.range.start.character,
                d.range.end.line, d.range.end.character
            );
            const diag = new vscode.Diagnostic(range, d.message, d.severity === 4
                ? vscode.DiagnosticSeverity.Information
                : vscode.DiagnosticSeverity.Error);
            diag.source = d.source || 'qw';
            return diag;
        });
        diagnostics.set(uri, items);
    }

    request(method, params) {
        const id = ++this.seq;
        const body = JSON.stringify({ jsonrpc: '2.0', id, method, params });
        return new Promise((resolve, reject) => {
            this.pending.set(id, { resolve, reject });
            this.proc.stdin.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
            setTimeout(() => {
                if (this.pending.delete(id)) reject(new Error(method + ' timed out'));
            }, 5000);
        });
    }

    notify(method, params) {
        const body = JSON.stringify({ jsonrpc: '2.0', method, params });
        this.proc.stdin.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
    }

    async start() {
        const caps = await this.request('initialize', {
            processId: process.pid,
            clientInfo: { name: 'vscode-qw' },
            rootUri: vscode.workspace.rootPath ? vscode.Uri.file(vscode.workspace.rootPath).toString() : null,
            capabilities: {},
            initializationOptions: { strict: this.cfg.strict },
        });
        this.notify('initialized', {});
        this.status('ready');
        out.appendLine('server ready: ' + JSON.stringify(caps && caps.serverInfo));
        return caps;
    }

    open(doc) {
        this.notify('textDocument/didOpen', {
            textDocument: { uri: uriOf(doc), languageId: 'qw', version: doc.version, text: doc.getText() },
        });
    }
    change(doc) {
        this.notify('textDocument/didChange', {
            textDocument: { uri: uriOf(doc), version: doc.version },
            contentChanges: [{ text: doc.getText() }],
        });
    }
    close(doc) {
        this.notify('textDocument/didClose', { textDocument: { uri: uriOf(doc) } });
    }
    stop() {
        this.stopped = true;
        try {
            this.request('shutdown', {}).then(() => {
                this.notify('exit', {});
                this.proc.kill();
            }).catch(() => this.proc.kill());
        } catch (e) {
            this.proc.kill();
        }
    }
}

function splitCommand(raw) {
    const p = String(raw).trim();
    if (path.isAbsolute(p)) return [p];
    // Allow "qw" or a relative path; on Windows .exe resolution is automatic.
    return [p];
}

function positionOf(pos) {
    return { line: pos.line, character: pos.character };
}

function activate(context) {
    out = vscode.window.createOutputChannel('QW');
    diagnostics = vscode.languages.createDiagnosticCollection('qw');
    status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 90);
    status.command = 'qw.runActiveFile';
    context.subscriptions.push(out, diagnostics, status);

    const cfg = config();
    const doc = () => {
        const ed = vscode.window.activeTextEditor;
        if (!ed || ed.document.languageId !== 'qw') return null;
        return ed.document;
    };

    const start = async () => {
        try {
            server = new QwServer(cfg);
            context.subscriptions.push({ dispose: () => server && server.stop() });
            await server.start();
            for (const d of vscode.workspace.textDocuments) {
                if (d.languageId === 'qw' && !d.isUntitled) server.open(d);
            }
        } catch (e) {
            out.appendLine('could not start QW language server: ' + e.message);
            out.appendLine('set "qw.compilerPath" to the full path of qw.exe, then run "QW: Restart language server"');
            status.text = '$(error) QW · no LSP';
            status.show();
        }
    };
    status.show();
    start();

    context.subscriptions.push(
        vscode.workspace.onDidOpenTextDocument((d) => {
            if (d.languageId === 'qw' && server) server.open(d);
        }),
        vscode.workspace.onDidCloseTextDocument((d) => {
            if (d.languageId === 'qw' && server) server.close(d);
            diagnostics.delete(d.uri);
        }),
        vscode.workspace.onDidChangeTextDocument((e) => {
            if (e.document.languageId === 'qw' && server) server.change(e.document);
        }),
        vscode.window.onDidChangeActiveTextEditor((ed) => {
            if (ed && ed.document.languageId === 'qw' && server && !ed.document.isUntitled) {
                server.open(ed.document);
            }
        })
    );

    if (cfg.hover) {
        context.subscriptions.push(
            vscode.languages.registerHoverProvider('qw', {
                async provideHover(document, position) {
                    if (!server) return null;
                    const res = await server.request('textDocument/hover', {
                        textDocument: { uri: uriOf(document) },
                        position: positionOf(position),
                    });
                    if (!res || !res.contents) return null;
                    const value = typeof res.contents === 'string' ? res.contents : res.contents.value;
                    return new vscode.Hover(new vscode.MarkdownString(value));
                },
            })
        );
    }

    if (cfg.completion) {
        context.subscriptions.push(
            vscode.languages.registerCompletionItemProvider('qw', {
                async provideCompletionItems(document, position) {
                    if (!server) return null;
                    const res = await server.request('textDocument/completion', {
                        textDocument: { uri: uriOf(document) },
                        position: positionOf(position),
                    });
                    const items = (res && res.items) || [];
                    return items.map((it) => {
                        const kind = mapKind(it.kind);
                        const ci = new vscode.CompletionItem(it.label, kind);
                        if (it.detail) ci.detail = it.detail;
                        return ci;
                    });
                },
            }, '.', '(')
        );
    }

    const runInTerminal = (verb, file, label) => {
        const term = vscode.window.createTerminal({ name: 'QW ' + label, cwd: path.dirname(file) });
        term.show();
        const q = String(cfg.compilerPath).includes(' ') ? '"' + cfg.compilerPath + '"' : cfg.compilerPath;
        term.sendText(q + ' ' + verb + ' "' + path.basename(file) + '"' + (cfg.strict ? '' : ' --relaxed'), true);
    };

    const cmds = {
        'qw.runActiveFile': 'run',
        'qw.checkActiveFile': 'check',
        'qw.emitRust': 'emit',
        'qw.buildExe': 'build',
    };
    for (const [command, verb] of Object.entries(cmds)) {
        context.subscriptions.push(
            vscode.commands.registerCommand(command, () => {
                const d = doc();
                if (!d) {
                    vscode.window.showWarningMessage('Open a .qw file first.');
                    return;
                }
                runInTerminal(verb, d.fileName, verb);
            })
        );
    }

    context.subscriptions.push(
        vscode.commands.registerCommand('qw.restartServer', async () => {
            if (server) server.stop();
            diagnostics.clear();
            await start();
            vscode.window.showInformationMessage('QW language server restarted.');
        }),
        vscode.commands.registerCommand('qw.showOutput', () => out.show())
    );
}

function mapKind(k) {
    switch (k) {
        case 3: return vscode.CompletionItemKind.Function;
        case 5: return vscode.CompletionItemKind.Field;
        case 6: return vscode.CompletionItemKind.Variable;
        case 14: return vscode.CompletionItemKind.Keyword;
        case 22: return vscode.CompletionItemKind.Struct;
        default: return vscode.CompletionItemKind.Text;
    }
}

function deactivate() {
    if (server) server.stop();
}

module.exports = { activate, deactivate };
