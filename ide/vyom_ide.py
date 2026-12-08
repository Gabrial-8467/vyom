#!/usr/bin/env python3
"""Vyom Desktop IDE — VS Code-inspired GTK4 + Libadwaita + GtkSourceView 5 IDE."""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
gi.require_version("GtkSource", "5")
gi.require_version("Gdk", "4.0")
gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
gi.require_version("GObject", "2.0")

from gi.repository import Adw, Gdk, Gio, GLib, GObject, Gtk, GtkSource

GtkSource.init()

CSS = """
window, .background {
    background-color: #16121f;
    color: #e2ddf0;
}
.vscode-titlebar {
    background-color: #14101c;
    border-bottom: 1px solid #2b233a;
    min-height: 36px;
    padding: 0 6px;
}
.titlebar-menu-btn {
    padding: 3px 8px;
    border-radius: 4px;
    font-size: 12.5px;
    color: #cfc7e6;
}
.titlebar-menu-btn:hover {
    background-color: #262033;
    color: #ffffff;
}
.workspace-pill {
    background-color: #201a2c;
    border: 1px solid #312844;
    border-radius: 6px;
    padding: 2px 14px;
    font-size: 12.5px;
    color: #bfb7d6;
}
.workspace-pill:hover {
    background-color: #282038;
    border-color: #4c3d6b;
    color: #ffffff;
}
.quick-open-box {
    background-color: #1c1726;
    padding: 8px;
}
.activity-bar {
    background-color: #14101c;
    border-right: 1px solid #2b233a;
    min-width: 48px;
}
.activity-btn {
    border-radius: 0px;
    padding: 12px 0px;
    border-left: 2px solid transparent;
    color: #7e7499;
}
.activity-btn:hover {
    color: #e2ddf0;
}
.activity-btn-active {
    border-left: 2px solid #e2ddf0;
    color: #ffffff;
}
.sidebar-panel {
    background-color: #181421;
    border-right: 1px solid #2b233a;
}
.sidebar-header {
    padding: 8px 12px;
    font-weight: 700;
    font-size: 11px;
    letter-spacing: 0.08em;
    color: #eab308;
}
.tree-row {
    padding: 3px 6px;
    font-size: 13px;
}
.breadcrumbs-bar {
    background-color: #1a1624;
    border-bottom: 1px solid #251e33;
    padding: 3px 12px;
    font-size: 12px;
    color: #9c92b8;
}
.editor-view {
    font-family: "JetBrains Mono", "Fira Code", "Cascadia Code", "DejaVu Sans Mono", monospace;
    font-size: 11.5pt;
}
.minimap {
    background-color: #16121f;
    border-left: 1px solid #251e33;
}
.bottom-panel {
    background-color: #16121f;
    border-top: 1px solid #2b233a;
}
.panel-header {
    background-color: #181421;
    border-bottom: 1px solid #251e33;
    padding: 2px 8px;
}
.panel-tab-btn {
    padding: 5px 10px;
    border-radius: 0px;
    border-bottom: 2px solid transparent;
    font-size: 12px;
    color: #8e84a8;
}
.panel-tab-btn:hover {
    color: #e2ddf0;
}
.panel-tab-active {
    border-bottom: 2px solid #a855f7;
    color: #ffffff;
    font-weight: 600;
}
.output-view {
    font-family: "JetBrains Mono", "Fira Code", "DejaVu Sans Mono", monospace;
    font-size: 10.5pt;
    background-color: #130f1b;
    color: #d6cff0;
    padding: 8px;
}
.vscode-statusbar {
    background-color: #14101c;
    border-top: 1px solid #2b233a;
    padding: 2px 10px;
    font-size: 11.5px;
    color: #a99ec4;
    min-height: 24px;
}
.status-pill-btn {
    padding: 1px 6px;
    border-radius: 3px;
    font-size: 11.5px;
}
.diag-ok {
    color: #4ade80;
}
.diag-err {
    color: #f87171;
    font-weight: 600;
}
.find-bar {
    background-color: #201a2c;
    border-bottom: 1px solid #2b233a;
    padding: 6px 10px;
}
.dbg-toolbar {
    background-color: #1a1624;
    border-bottom: 1px solid #2b233a;
    padding: 4px 8px;
}
tabbar {
    background-color: #14101c;
    border-bottom: 1px solid #251e33;
}
tabbar tab {
    min-height: 32px;
}
"""

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", ".venv", "venv"}
DBG_PREFIX = "@@VYOM_DBG@@ "
SESSION_PATH = Path.home() / ".config" / "vyom" / "ide.json"
PAIRS = {"(": ")", "{": "}", "[": "]", '"': '"', "'": "'"}

VYOM_KEYWORDS = [
    "fn", "let", "const", "if", "else", "while", "for", "in", "return",
    "break", "continue", "class", "interface", "implements", "extends",
    "abstract", "static", "public", "private", "protected", "this", "super",
    "new", "import", "export", "from", "as", "match", "case", "default",
    "try", "catch", "throw", "finally", "is", "async", "await", "true",
    "false", "null", "int", "float", "string", "bool", "void", "any",
]


def find_vyom_bin() -> str:
    env_bin = os.environ.get("VYOM_BIN")
    if env_bin and os.path.isfile(env_bin):
        return env_bin
    for candidate in (
        shutil.which("vyom"),
        str(Path.home() / ".local" / "bin" / "vyom"),
        str(Path(__file__).resolve().parent.parent / "target" / "release" / "vyom"),
    ):
        if candidate and os.path.isfile(candidate):
            return candidate
    return "vyom"


def path_to_uri(path: Path | None, fallback_id: int = 0) -> str:
    if path is not None:
        return path.resolve().as_uri()
    return f"file:///untitled_{fallback_id}.vyom"


class FileNode(GObject.Object):
    """Tree node representing a file or folder in the Explorer."""

    def __init__(self, path: Path, is_dir: bool):
        super().__init__()
        self.path = path
        self.is_dir = is_dir


class LspClient:
    """Lightweight JSON-RPC stdio client for `vyom lsp`."""

    def __init__(self, vyom_bin: str, on_diagnostics):
        self.vyom_bin = vyom_bin
        self.on_diagnostics = on_diagnostics
        self.proc: subprocess.Popen | None = None
        self._lock = threading.Lock()
        self._next_id = 1
        self._pending: dict[int, tuple[threading.Event, dict | None]] = {}
        self._versions: dict[str, int] = {}
        self._start()

    def _start(self):
        try:
            self.proc = subprocess.Popen(
                [self.vyom_bin, "lsp"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
            threading.Thread(target=self._reader_loop, daemon=True).start()
            self.request("initialize", {"processId": os.getpid(), "rootUri": None, "capabilities": {}})
            self.notify("initialized", {})
        except Exception:
            self.proc = None

    def _send(self, payload: dict):
        if not self.proc or not self.proc.stdin:
            return
        body = json.dumps(payload).encode("utf-8")
        header = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii")
        try:
            with self._lock:
                self.proc.stdin.write(header + body)
                self.proc.stdin.flush()
        except Exception:
            pass

    def notify(self, method: str, params: dict):
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method: str, params: dict, timeout: float = 1.5) -> dict | None:
        if not self.proc:
            return None
        with self._lock:
            req_id = self._next_id
            self._next_id += 1
            ev = threading.Event()
            self._pending[req_id] = (ev, None)
        self._send({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params})
        if ev.wait(timeout):
            with self._lock:
                _, resp = self._pending.pop(req_id, (ev, None))
            return resp
        with self._lock:
            self._pending.pop(req_id, None)
        return None

    def _reader_loop(self):
        assert self.proc and self.proc.stdout
        stream = self.proc.stdout
        while True:
            content_len = 0
            while True:
                line = stream.readline()
                if not line:
                    return
                s = line.decode("ascii", errors="ignore").strip()
                if not s:
                    break
                if s.lower().startswith("content-length:"):
                    content_len = int(s.split(":", 1)[1].strip())
            if content_len <= 0:
                continue
            raw = stream.read(content_len)
            if not raw:
                return
            try:
                msg = json.loads(raw.decode("utf-8", errors="replace"))
            except Exception:
                continue
            if "id" in msg and msg["id"] in self._pending:
                with self._lock:
                    ev, _ = self._pending[msg["id"]]
                    self._pending[msg["id"]] = (ev, msg)
                    ev.set()
            elif msg.get("method") == "textDocument/publishDiagnostics":
                params = msg.get("params", {})
                uri = params.get("uri", "")
                diags = params.get("diagnostics", [])
                GLib.idle_add(self.on_diagnostics, uri, diags)

    def did_open_or_change(self, uri: str, text: str):
        ver = self._versions.get(uri, 0) + 1
        self._versions[uri] = ver
        if ver == 1:
            self.notify(
                "textDocument/didOpen",
                {"textDocument": {"uri": uri, "languageId": "vyom", "version": ver, "text": text}},
            )
        else:
            self.notify(
                "textDocument/didChange",
                {"textDocument": {"uri": uri, "version": ver}, "contentChanges": [{"text": text}]},
            )

    def completion(self, uri: str, line: int, col: int) -> list[dict]:
        resp = self.request(
            "textDocument/completion",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        if not resp:
            return []
        res = resp.get("result")
        if isinstance(res, list):
            return res
        if isinstance(res, dict):
            return res.get("items", [])
        return []

    def hover(self, uri: str, line: int, col: int) -> str | None:
        resp = self.request(
            "textDocument/hover",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        if not resp or not resp.get("result"):
            return None
        contents = resp["result"].get("contents")
        if isinstance(contents, dict):
            return contents.get("value")
        if isinstance(contents, str):
            return contents
        return None

    def definition(self, uri: str, line: int, col: int) -> tuple[str, int, int] | None:
        resp = self.request(
            "textDocument/definition",
            {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}},
        )
        if not resp or not resp.get("result"):
            return None
        res = resp["result"]
        loc = res[0] if isinstance(res, list) and res else res
        if not isinstance(loc, dict) or "uri" not in loc:
            return None
        start = loc.get("range", {}).get("start", {})
        return loc["uri"], int(start.get("line", 0)) + 1, int(start.get("character", 0))

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()


class VyomProposal(GObject.Object, GtkSource.CompletionProposal):
    def __init__(self, label: str, detail: str = ""):
        super().__init__()
        self.label = label
        self.detail = detail

    def do_get_typed_text(self) -> str:
        return self.label


class VyomCompletionProvider(GObject.Object, GtkSource.CompletionProvider):
    """Provides Vyom LSP + keyword + local identifier completions."""

    def __init__(self, window: "VyomIdeWindow"):
        super().__init__()
        self.window = window

    def do_get_title(self) -> str:
        return "Vyom"

    def do_get_priority(self, _ctx) -> int:
        return 100

    def do_populate_async(self, context, _cancellable, callback, user_data):
        task = Gio.Task.new(self, None, callback, user_data)
        word = context.get_word() or ""
        tab = self.window.current_tab()
        items: list[tuple[str, str]] = []
        seen: set[str] = set()

        if tab is not None:
            it = tab.buffer.get_iter_at_mark(tab.buffer.get_insert())
            for item in self.window.lsp.completion(tab.uri(), it.get_line(), it.get_line_offset()):
                lbl = item.get("label", "")
                if lbl and lbl not in seen and lbl.startswith(word):
                    seen.add(lbl)
                    items.append((lbl, item.get("detail", "")))
            for ident in set(re.findall(r"\b[A-Za-z_][A-Za-z0-9_]*\b", tab.get_text())):
                if ident not in seen and ident.startswith(word) and ident != word:
                    seen.add(ident)
                    items.append((ident, "identifier"))

        for kw in VYOM_KEYWORDS:
            if kw not in seen and kw.startswith(word):
                seen.add(kw)
                items.append((kw, "keyword"))

        store = Gio.ListStore.new(VyomProposal)
        for lbl, det in sorted(items, key=lambda x: x[0])[:60]:
            store.append(VyomProposal(lbl, det))
        task.return_value(store)

    def do_populate_finish(self, result):
        ok, store = result.propagate_value()
        return store if ok else Gio.ListStore.new(VyomProposal)

    def do_display(self, _ctx, proposal, cell):
        col = cell.get_column()
        if col == GtkSource.CompletionColumn.TYPED_TEXT:
            cell.set_text(proposal.label)
        elif col == GtkSource.CompletionColumn.COMMENT:
            cell.set_text(proposal.detail)

    def do_activate(self, context, proposal):
        ok, start, end = context.get_bounds()
        if ok:
            buf = start.get_buffer()
            buf.begin_user_action()
            buf.delete(start, end)
            buf.insert(start, proposal.label)
            buf.end_user_action()


class EditorTab:
    """Represents one open editor tab."""

    _untitled_counter = 0

    def __init__(self, window: "VyomIdeWindow", path: Path | None, content: str):
        self.window = window
        self.path = path
        EditorTab._untitled_counter += 1
        self._id = EditorTab._untitled_counter
        self.untitled_name = f"untitled_{self._id}.vyom"
        self.dirty = False
        self.font_pt = 11.5
        self.breakpoints: set[int] = set()
        self._diag_timer_id: int | None = None
        self._autosave_timer_id: int | None = None

        self.buffer = GtkSource.Buffer()
        self.buffer.set_highlight_matching_brackets(True)
        self.buffer.set_highlight_syntax(True)

        if window.vyom_lang is not None:
            self.buffer.set_language(window.vyom_lang)
        if window.style_scheme is not None:
            self.buffer.set_style_scheme(window.style_scheme)

        self.error_tag = self.buffer.create_tag("diag-error", underline=4, background="#3b1820")
        self.bp_tag = self.buffer.create_tag("breakpoint-line", background="#3b1d2e")
        self.dbg_line_tag = self.buffer.create_tag("debug-current-line", background="#3f3618")

        self.buffer.begin_irreversible_action()
        self.buffer.set_text(content)
        self.buffer.end_irreversible_action()
        self.buffer.set_modified(False)

        self.view = GtkSource.View.new_with_buffer(self.buffer)
        self.view.set_show_line_numbers(True)
        self.view.set_highlight_current_line(True)
        self.view.set_auto_indent(True)
        self.view.set_indent_on_tab(True)
        self.view.set_tab_width(4)
        self.view.set_insert_spaces_instead_of_tabs(True)
        self.view.set_smart_backspace(True)
        self.view.set_monospace(True)
        self.view.set_left_margin(8)
        self.view.set_right_margin(12)
        self.view.set_top_margin(8)
        self.view.set_bottom_margin(8)
        self.view.add_css_class("editor-view")
        self.view.add_css_class(f"editor-tab-{self._id}")
        self.view.set_has_tooltip(True)
        self.view.connect("query-tooltip", self._on_query_tooltip)

        self.view.get_completion().add_provider(window.completion_provider)

        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.connect("key-pressed", self._on_view_key_pressed)
        self.view.add_controller(key_ctrl)

        click_ctrl = Gtk.GestureClick()
        click_ctrl.set_button(1)
        click_ctrl.connect("pressed", self._on_view_clicked)
        self.view.add_controller(click_ctrl)

        self.font_css_provider = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            self.font_css_provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        )
        self.apply_font_size()

        self.scrolled = Gtk.ScrolledWindow()
        self.scrolled.set_hexpand(True)
        self.scrolled.set_vexpand(True)
        self.scrolled.set_min_content_width(180)
        self.scrolled.set_min_content_height(120)
        self.scrolled.set_child(self.view)

        self.minimap = GtkSource.Map()
        self.minimap.set_view(self.view)
        self.minimap.add_css_class("minimap")
        self.minimap.set_hexpand(False)
        self.minimap.set_size_request(95, -1)

        self.container = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        self.container.append(self.scrolled)
        self.container.append(self.minimap)

        self.search_settings = GtkSource.SearchSettings()
        self.search_settings.set_wrap_around(True)
        self.search_context = GtkSource.SearchContext.new(self.buffer, self.search_settings)
        self.search_context.set_highlight(True)

        self.buffer.connect("changed", self._on_changed)
        self.buffer.connect("notify::cursor-position", self._on_cursor_moved)

        self.page = None

    def uri(self) -> str:
        return path_to_uri(self.path, self._id)

    def title(self) -> str:
        name = self.path.name if self.path else self.untitled_name
        return f"• {name}" if self.dirty else name

    def get_text(self) -> str:
        start, end = self.buffer.get_bounds()
        return self.buffer.get_text(start, end, True)

    def set_text_preserve_cursor(self, new_text: str):
        it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
        line, col = it.get_line(), it.get_line_offset()
        self.buffer.begin_user_action()
        start, end = self.buffer.get_bounds()
        self.buffer.delete(start, end)
        self.buffer.insert(self.buffer.get_start_iter(), new_text)
        self.buffer.end_user_action()
        target_line = min(line, max(0, self.buffer.get_line_count() - 1))
        ok, target_it = self.buffer.get_iter_at_line_offset(target_line, 0)
        if ok:
            target_it.set_line_offset(min(col, target_it.get_chars_in_line()))
            self.buffer.place_cursor(target_it)

    def apply_font_size(self):
        self.font_css_provider.load_from_data(
            f".editor-tab-{self._id} {{ font-size: {self.font_pt:.1f}pt; }}".encode()
        )

    def zoom(self, delta: float):
        self.font_pt = max(8.0, min(28.0, self.font_pt + delta))
        self.apply_font_size()

    def jump_to_line(self, line_1based: int, col: int = 0):
        line_idx = max(0, min(line_1based - 1, self.buffer.get_line_count() - 1))
        ok, it = self.buffer.get_iter_at_line(line_idx)
        if ok:
            it.set_line_offset(min(col, it.get_chars_in_line()))
            self.buffer.place_cursor(it)
            self.view.scroll_to_iter(it, 0.2, False, 0.0, 0.5)
            self.view.grab_focus()

    def _apply_line_tag(self, tag, line_1based: int):
        idx = max(0, min(line_1based - 1, self.buffer.get_line_count() - 1))
        ok, lstart = self.buffer.get_iter_at_line(idx)
        if ok:
            lend = lstart.copy()
            if not lend.ends_line():
                lend.forward_to_line_end()
            self.buffer.apply_tag(tag, lstart, lend)

    def set_diagnostics(self, lines: list[int]):
        start, end = self.buffer.get_bounds()
        self.buffer.remove_tag(self.error_tag, start, end)
        for ln in lines:
            if ln >= 1:
                self._apply_line_tag(self.error_tag, ln)

    def refresh_breakpoint_tags(self):
        start, end = self.buffer.get_bounds()
        self.buffer.remove_tag(self.bp_tag, start, end)
        for ln in self.breakpoints:
            self._apply_line_tag(self.bp_tag, ln)

    def set_debug_line(self, line_1based: int | None):
        start, end = self.buffer.get_bounds()
        self.buffer.remove_tag(self.dbg_line_tag, start, end)
        if line_1based is not None and line_1based >= 1:
            self._apply_line_tag(self.dbg_line_tag, line_1based)
            self.jump_to_line(line_1based)

    def toggle_comment(self):
        if self.buffer.get_has_selection():
            s_it, e_it = self.buffer.get_selection_bounds()
            start_ln, end_ln = s_it.get_line(), e_it.get_line()
            if e_it.get_line_offset() == 0 and end_ln > start_ln:
                end_ln -= 1
        else:
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            start_ln = end_ln = it.get_line()

        lines_text = []
        for ln in range(start_ln, end_ln + 1):
            _, ls = self.buffer.get_iter_at_line(ln)
            le = ls.copy()
            if not le.ends_line():
                le.forward_to_line_end()
            lines_text.append(self.buffer.get_text(ls, le, True))

        all_commented = all(t.lstrip().startswith("//") for t in lines_text if t.strip())
        self.buffer.begin_user_action()
        for offset, text in enumerate(lines_text):
            ln = start_ln + offset
            _, ls = self.buffer.get_iter_at_line(ln)
            le = ls.copy()
            if not le.ends_line():
                le.forward_to_line_end()
            if all_commented:
                new_t = re.sub(r"^(\s*)//\s?", r"\1", text, count=1)
            else:
                indent = re.match(r"^\s*", text).group(0)
                new_t = f"{indent}// {text[len(indent):]}" if text.strip() else text
            self.buffer.delete(ls, le)
            _, ins = self.buffer.get_iter_at_line(ln)
            self.buffer.insert(ins, new_t)
        self.buffer.end_user_action()

    def _on_view_key_pressed(self, _ctrl, keyval, _keycode, state):
        if state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK):
            return False
        uc = Gdk.keyval_to_unicode(keyval)
        ch = chr(uc) if uc else ""

        if ch in (")", "}", "]", '"', "'"):
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            if it.get_char() == ch:
                it.forward_char()
                self.buffer.place_cursor(it)
                return True

        if ch in PAIRS and not self.buffer.get_has_selection():
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            nxt = it.get_char()
            if not nxt.isalnum() and nxt != "_":
                self.buffer.begin_user_action()
                self.buffer.insert(it, ch + PAIRS[ch])
                self.buffer.end_user_action()
                cur = self.buffer.get_iter_at_mark(self.buffer.get_insert())
                cur.backward_char()
                self.buffer.place_cursor(cur)
                return True

        if keyval == Gdk.KEY_BackSpace and not self.buffer.get_has_selection():
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            nxt = it.get_char()
            prev_it = it.copy()
            if prev_it.backward_char() and PAIRS.get(prev_it.get_char()) == nxt:
                del_end = it.copy()
                del_end.forward_char()
                self.buffer.begin_user_action()
                self.buffer.delete(prev_it, del_end)
                self.buffer.end_user_action()
                return True
        return False

    def _on_view_clicked(self, gesture, _n_press, x, y):
        if gesture.get_current_event_state() & Gdk.ModifierType.CONTROL_MASK:
            bx, by = self.view.window_to_buffer_coords(Gtk.TextWindowType.WIDGET, int(x), int(y))
            ok, it = self.view.get_iter_at_location(bx, by)
            if ok:
                self.window.goto_definition_at(self, it.get_line(), it.get_line_offset())

    def _on_query_tooltip(self, _view, x, y, _keyboard_mode, tooltip):
        bx, by = self.view.window_to_buffer_coords(Gtk.TextWindowType.WIDGET, int(x), int(y))
        ok, it = self.view.get_iter_at_location(bx, by)
        if not ok:
            return False
        hover = self.window.lsp.hover(self.uri(), it.get_line(), it.get_line_offset())
        if hover:
            tooltip.set_text(hover)
            return True
        return False

    def _on_changed(self, _buf):
        self.dirty = True
        if self.page is not None:
            self.page.set_title(self.title())
        self.window.update_statusbar_for_tab(self)
        if self._diag_timer_id is not None:
            GLib.source_remove(self._diag_timer_id)
        self._diag_timer_id = GLib.timeout_add(300, self._trigger_lsp_sync)
        if self.window.auto_save and self.path is not None:
            if self._autosave_timer_id is not None:
                GLib.source_remove(self._autosave_timer_id)
            self._autosave_timer_id = GLib.timeout_add(600, self._trigger_autosave)

    def _trigger_autosave(self):
        self._autosave_timer_id = None
        if self.window.auto_save and self.dirty and self.path is not None:
            self.window._write_tab(self)
        return False

    def _trigger_lsp_sync(self):
        self._diag_timer_id = None
        self.window.lsp.did_open_or_change(self.uri(), self.get_text())
        return False

    def _on_cursor_moved(self, _buf, _pspec):
        self.window.update_statusbar_for_tab(self)


class VyomIdeWindow(Adw.ApplicationWindow):
    """Main VS Code-style Vyom IDE window."""

    def __init__(self, app: Adw.Application, initial_target: str | None):
        super().__init__(application=app, title="Vyom IDE")
        self.set_default_size(1400, 880)

        self.vyom_bin = find_vyom_bin()
        self.vyom_lang, self.style_scheme = self._init_gtksource()
        self.lsp = LspClient(self.vyom_bin, self._on_lsp_diagnostics)
        self.completion_provider = VyomCompletionProvider(self)

        self.tabs_by_page: dict[Adw.TabPage, EditorTab] = {}
        self.running_proc: subprocess.Popen | None = None
        self.debug_proc: subprocess.Popen | None = None
        self.debug_tab: EditorTab | None = None

        session = self._load_session()
        self.auto_save: bool = bool(session.get("auto_save", False))

        target_path = Path(initial_target).resolve() if initial_target else None
        if target_path and target_path.is_dir():
            self.workspace_dir: Path | None = target_path
            initial_file = None
        elif target_path:
            self.workspace_dir = target_path.parent
            initial_file = target_path
        else:
            self.workspace_dir = None
            initial_file = None

        self._register_actions()
        self._build_ui()
        self._bind_shortcuts()

        if session:
            if pos := session.get("main_paned"):
                self.main_paned.set_position(pos)
            if pos := session.get("right_paned"):
                self.right_paned.set_position(pos)
            if "sidebar_visible" in session:
                self._set_sidebar_visible(bool(session["sidebar_visible"]))
            if "panel_visible" in session:
                self._set_panel_visible(bool(session["panel_visible"]))

        self.refresh_file_tree()

        if initial_file is not None:
            self.open_file(initial_file)
        else:
            self._sync_editor_stack()

        self.connect("close-request", self._on_close_request)

    def _init_gtksource(self):
        lm = GtkSource.LanguageManager.get_default()
        ide_dir = str(Path(__file__).resolve().parent)
        paths = lm.get_search_path() or []
        if ide_dir not in paths:
            lm.set_search_path([ide_dir] + list(paths))
        lang = lm.get_language("vyom")

        sm = GtkSource.StyleSchemeManager.get_default()
        scheme = None
        for name in ("Adwaita-dark", "oblivion", "cobalt", "classic-dark", "kate-dark"):
            scheme = sm.get_scheme(name)
            if scheme is not None:
                break
        return lang, scheme

    def _register_actions(self):
        actions = {
            "new": lambda *_: self.new_tab(),
            "open": lambda *_: self.prompt_open_file(),
            "open-folder": lambda *_: self.prompt_open_folder(),
            "save": lambda *_: self.save_current(),
            "close-tab": lambda *_: self.close_current_tab(),
            "quit": lambda *_: self.close(),
            "undo": lambda *_: self._edit_action("undo"),
            "redo": lambda *_: self._edit_action("redo"),
            "cut": lambda *_: self._edit_action("cut"),
            "copy": lambda *_: self._edit_action("copy"),
            "paste": lambda *_: self._edit_action("paste"),
            "find": lambda *_: self.toggle_find_bar(True, show_replace=False),
            "replace": lambda *_: self.toggle_find_bar(True, show_replace=True),
            "comment": lambda *_: self.current_tab().toggle_comment() if self.current_tab() else None,
            "format": lambda *_: self.format_current(),
            "toggle-sidebar": lambda *_: self._set_sidebar_visible(not self.sidebar_box.get_visible()),
            "toggle-panel": lambda *_: self._set_panel_visible(not self.bottom_box.get_visible()),
            "run": lambda *_: self.run_current(),
            "run-project": lambda *_: self.run_project(),
            "run-tests": lambda *_: self.run_project_tests(),
            "debug": lambda *_: self.start_debug(),
            "breakpoint": lambda *_: self.toggle_breakpoint_current(),
            "shortcuts": lambda *_: self.show_shortcuts_dialog(),
            "about": lambda *_: self.show_about_dialog(),
        }
        for name, cb in actions.items():
            act = Gio.SimpleAction.new(name, None)
            act.connect("activate", cb)
            self.add_action(act)

        auto_save_act = Gio.SimpleAction.new_stateful(
            "auto-save", None, GLib.Variant.new_boolean(self.auto_save)
        )
        auto_save_act.connect("change-state", self._on_toggle_auto_save)
        self.add_action(auto_save_act)

    def _on_toggle_auto_save(self, action, value):
        enabled = value.get_boolean()
        action.set_state(value)
        self.auto_save = enabled
        if enabled:
            for tab in list(self.tabs_by_page.values()):
                if tab.dirty and tab.path is not None:
                    self._write_tab(tab)
        self.status_autosave.set_text(f"Auto Save: {'On' if enabled else 'Off'}")

    def _edit_action(self, op: str):
        tab = self.current_tab()
        if not tab:
            return
        if op == "undo" and tab.buffer.get_can_undo():
            tab.buffer.undo()
        elif op == "redo" and tab.buffer.get_can_redo():
            tab.buffer.redo()
        elif op == "cut":
            tab.buffer.cut_clipboard(Gdk.Display.get_default().get_clipboard(), True)
        elif op == "copy":
            tab.buffer.copy_clipboard(Gdk.Display.get_default().get_clipboard())
        elif op == "paste":
            tab.buffer.paste_clipboard(Gdk.Display.get_default().get_clipboard(), None, True)

    def close_current_tab(self):
        if page := self.tab_view.get_selected_page():
            self.tab_view.close_page(page)

    def show_shortcuts_dialog(self):
        msg = (
            "Ctrl+N — New File\n"
            "Ctrl+O — Open File\n"
            "Ctrl+Shift+O — Open Folder\n"
            "Ctrl+S — Save File\n"
            "Ctrl+W — Close Tab\n"
            "Ctrl+B — Toggle Explorer Sidebar\n"
            "Ctrl+J — Toggle Bottom Panel\n"
            "Ctrl+F / Ctrl+H — Find / Replace\n"
            "Ctrl+/ — Toggle Comment\n"
            "F5 / Ctrl+R — Run File\n"
            "Shift+F5 — Start Debugger\n"
            "F9 — Toggle Breakpoint\n"
            "F10 / F11 / Shift+F11 — Step Over / Into / Out\n"
            "F12 / Ctrl+Click — Go to Definition"
        )
        dlg = Adw.AlertDialog.new("Keyboard Shortcuts", msg)
        dlg.add_response("ok", "Close")
        dlg.present(self)

    def show_about_dialog(self):
        dlg = Adw.AlertDialog.new(
            "About Vyom IDE",
            "Vyom IDE v1.0.0\nVS Code-inspired native GTK4 + Libadwaita IDE for Vyom.",
        )
        dlg.add_response("ok", "Close")
        dlg.present(self)

    def _build_titlebar(self) -> Gtk.WindowHandle:
        handle = Gtk.WindowHandle()
        bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        bar.add_css_class("vscode-titlebar")

        # Left: App mark + File / Edit / View / Run / Help menus
        left = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        left.set_valign(Gtk.Align.CENTER)
        left.set_hexpand(False)
        logo = Gtk.Image.new_from_icon_name("text-x-script-symbolic")
        logo.set_margin_start(6)
        logo.set_margin_end(6)
        left.append(logo)

        file_menu = Gio.Menu()
        file_menu.append("New File (Ctrl+N)", "win.new")
        file_menu.append("Open File... (Ctrl+O)", "win.open")
        file_menu.append("Open Folder... (Ctrl+Shift+O)", "win.open-folder")
        file_menu.append("Save (Ctrl+S)", "win.save")
        file_menu.append("Auto Save", "win.auto-save")
        file_menu.append("Close Tab (Ctrl+W)", "win.close-tab")
        file_menu.append("Quit (Ctrl+Q)", "win.quit")

        edit_menu = Gio.Menu()
        edit_menu.append("Undo (Ctrl+Z)", "win.undo")
        edit_menu.append("Redo (Ctrl+Shift+Z)", "win.redo")
        edit_menu.append("Cut (Ctrl+X)", "win.cut")
        edit_menu.append("Copy (Ctrl+C)", "win.copy")
        edit_menu.append("Paste (Ctrl+V)", "win.paste")
        edit_menu.append("Find (Ctrl+F)", "win.find")
        edit_menu.append("Replace (Ctrl+H)", "win.replace")
        edit_menu.append("Toggle Comment (Ctrl+/)", "win.comment")
        edit_menu.append("Format Code", "win.format")

        view_menu = Gio.Menu()
        view_menu.append("Toggle Sidebar (Ctrl+B)", "win.toggle-sidebar")
        view_menu.append("Toggle Bottom Panel (Ctrl+J)", "win.toggle-panel")

        run_menu = Gio.Menu()
        run_menu.append("Run File (F5)", "win.run")
        run_menu.append("Run Project (vyom.toml)", "win.run-project")
        run_menu.append("Run Project Tests (vyom test)", "win.run-tests")
        run_menu.append("Start Debugging (Shift+F5)", "win.debug")
        run_menu.append("Toggle Breakpoint (F9)", "win.breakpoint")

        help_menu = Gio.Menu()
        help_menu.append("Keyboard Shortcuts", "win.shortcuts")
        help_menu.append("About Vyom IDE", "win.about")

        for title, model in (
            ("File", file_menu),
            ("Edit", edit_menu),
            ("View", view_menu),
            ("Run", run_menu),
            ("Help", help_menu),
        ):
            btn = Gtk.MenuButton(label=title, menu_model=model)
            btn.set_has_frame(False)
            btn.add_css_class("titlebar-menu-btn")
            left.append(btn)

        bar.append(left)

        # Center: VS Code Command Center / Quick Open search bar
        pill_wrap = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        pill_wrap.set_hexpand(True)
        pill_wrap.set_halign(Gtk.Align.CENTER)
        pill_wrap.set_valign(Gtk.Align.CENTER)

        self.command_center_btn = Gtk.Button()
        self.command_center_btn.add_css_class("workspace-pill")
        self.command_center_btn.set_tooltip_text("Quick Open (Ctrl+P) / Commands (Ctrl+Shift+P)")
        pill_inner = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        pill_inner.append(Gtk.Image.new_from_icon_name("system-search-symbolic"))
        self.workspace_pill = Gtk.Label(
            label=self.workspace_dir.name if self.workspace_dir else "Search files or >commands (Ctrl+P)"
        )
        self.workspace_pill.set_ellipsize(3)
        self.workspace_pill.set_width_chars(24)
        self.workspace_pill.set_max_width_chars(40)
        pill_inner.append(self.workspace_pill)
        self.command_center_btn.set_child(pill_inner)
        self.command_center_btn.connect("clicked", lambda *_: self.open_command_center(""))
        pill_wrap.append(self.command_center_btn)
        bar.append(pill_wrap)

        # Quick Open Popover anchored to Command Center
        self.quick_popover = Gtk.Popover()
        self.quick_popover.set_parent(self.command_center_btn)
        self.quick_popover.set_size_request(520, 340)
        qp_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        qp_box.add_css_class("quick-open-box")
        self.quick_entry = Gtk.SearchEntry()
        self.quick_entry.set_placeholder_text("Search files by name, :line, or >command...")
        self.quick_entry.connect("search-changed", lambda *_: self._refresh_quick_open())
        self.quick_entry.connect("activate", lambda *_: self._activate_first_quick_item())
        qp_box.append(self.quick_entry)
        self.quick_list = Gtk.ListBox()
        self.quick_list.connect("row-activated", self._on_quick_row_activated)
        qp_scroll = Gtk.ScrolledWindow()
        qp_scroll.set_vexpand(True)
        qp_scroll.set_child(self.quick_list)
        qp_box.append(qp_scroll)
        self.quick_popover.set_child(qp_box)

        # Right: Run, Debug, Layout toggles, WindowControls
        right = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        right.set_valign(Gtk.Align.CENTER)
        right.set_hexpand(False)

        self.run_btn = Gtk.Button(icon_name="media-playback-start-symbolic")
        self.run_btn.add_css_class("flat")
        self.run_btn.set_tooltip_text("Run File (F5 / Ctrl+R)")
        self.run_btn.connect("clicked", lambda *_: self.run_current())
        right.append(self.run_btn)

        self.debug_btn = Gtk.Button(icon_name="system-run-symbolic")
        self.debug_btn.add_css_class("flat")
        self.debug_btn.set_tooltip_text("Debug File (Shift+F5)")
        self.debug_btn.connect("clicked", lambda *_: self.start_debug())
        right.append(self.debug_btn)

        self.stop_btn = Gtk.Button(icon_name="media-playback-stop-symbolic")
        self.stop_btn.add_css_class("flat")
        self.stop_btn.set_tooltip_text("Stop Running / Debugging")
        self.stop_btn.set_sensitive(False)
        self.stop_btn.connect("clicked", lambda *_: self.stop_all())
        right.append(self.stop_btn)

        self.tb_sidebar_btn = Gtk.ToggleButton(icon_name="sidebar-show-symbolic")
        self.tb_sidebar_btn.add_css_class("flat")
        self.tb_sidebar_btn.set_active(True)
        self.tb_sidebar_btn.set_tooltip_text("Toggle Primary Side Bar (Ctrl+B)")
        self.tb_sidebar_btn.connect("toggled", lambda b: self._set_sidebar_visible(b.get_active()))
        right.append(self.tb_sidebar_btn)

        self.tb_panel_btn = Gtk.ToggleButton(icon_name="view-dual-symbolic")
        self.tb_panel_btn.add_css_class("flat")
        self.tb_panel_btn.set_active(True)
        self.tb_panel_btn.set_tooltip_text("Toggle Bottom Panel (Ctrl+J)")
        self.tb_panel_btn.connect("toggled", lambda b: self._set_panel_visible(b.get_active()))
        right.append(self.tb_panel_btn)

        win_ctrl = Gtk.WindowControls(side=Gtk.PackType.END)
        right.append(win_ctrl)
        bar.append(right)

        handle.set_child(bar)
        return handle

    def _build_ui(self):
        root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.set_content(root_box)

        root_box.append(self._build_titlebar())

        # Body: Activity Bar | Main Paned (Sidebar | Editor + Bottom Panel)
        body_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        body_box.set_vexpand(True)
        root_box.append(body_box)

        # Far-left VS Code Activity Bar
        act_bar = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        act_bar.add_css_class("activity-bar")

        self.act_explorer_btn = Gtk.Button(icon_name="folder-open-symbolic")
        self.act_explorer_btn.add_css_class("flat")
        self.act_explorer_btn.add_css_class("activity-btn")
        self.act_explorer_btn.add_css_class("activity-btn-active")
        self.act_explorer_btn.set_tooltip_text("Explorer (Ctrl+B)")
        self.act_explorer_btn.connect("clicked", lambda *_: self._switch_sidebar("explorer"))
        act_bar.append(self.act_explorer_btn)

        self.act_search_btn = Gtk.Button(icon_name="system-search-symbolic")
        self.act_search_btn.add_css_class("flat")
        self.act_search_btn.add_css_class("activity-btn")
        self.act_search_btn.set_tooltip_text("Search (Ctrl+Shift+F)")
        self.act_search_btn.connect("clicked", lambda *_: self.focus_sidebar_search())
        act_bar.append(self.act_search_btn)

        self.act_debug_btn = Gtk.Button(icon_name="system-run-symbolic")
        self.act_debug_btn.add_css_class("flat")
        self.act_debug_btn.add_css_class("activity-btn")
        self.act_debug_btn.set_tooltip_text("Run and Debug")
        self.act_debug_btn.connect("clicked", lambda *_: self._switch_sidebar("debug"))
        act_bar.append(self.act_debug_btn)

        spacer = Gtk.Box()
        spacer.set_vexpand(True)
        act_bar.append(spacer)

        help_act_btn = Gtk.Button(icon_name="preferences-system-symbolic")
        help_act_btn.add_css_class("flat")
        help_act_btn.add_css_class("activity-btn")
        help_act_btn.set_tooltip_text("Keyboard Shortcuts")
        help_act_btn.connect("clicked", lambda *_: self.show_shortcuts_dialog())
        act_bar.append(help_act_btn)

        body_box.append(act_bar)

        # Main horizontal split: Sidebar | Right Area
        self.main_paned = Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL)
        self.main_paned.set_hexpand(True)
        self.main_paned.set_vexpand(True)
        self.main_paned.set_position(260)
        body_box.append(self.main_paned)

        # Sidebar Stack (Explorer / Run & Debug)
        self.sidebar_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.sidebar_box.add_css_class("sidebar-panel")
        self.sidebar_box.set_size_request(210, -1)

        self.sidebar_stack = Gtk.Stack()
        self.sidebar_stack.set_vexpand(True)

        # Explorer view
        exp_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        sb_top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        sb_lbl = Gtk.Label(label="EXPLORER")
        sb_lbl.set_xalign(0.0)
        sb_lbl.set_hexpand(True)
        sb_lbl.add_css_class("sidebar-header")
        sb_top.append(sb_lbl)

        for icon, tip, cb in (
            ("document-new-symbolic", "New .vyom File", lambda *_: self.prompt_new_file(self.workspace_dir)),
            ("folder-new-symbolic", "New Folder", lambda *_: self.prompt_new_folder(self.workspace_dir)),
            ("view-refresh-symbolic", "Refresh Explorer", lambda *_: self.refresh_file_tree()),
        ):
            b = Gtk.Button(icon_name=icon)
            b.add_css_class("flat")
            b.set_tooltip_text(tip)
            b.connect("clicked", cb)
            sb_top.append(b)
        exp_box.append(sb_top)

        self.explorer_stack = Gtk.Stack()
        self.explorer_stack.set_vexpand(True)

        # Empty Explorer state
        empty_exp = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        empty_exp.set_margin_top(28)
        empty_exp.set_margin_start(14)
        empty_exp.set_margin_end(14)
        elbl = Gtk.Label(label="You have not yet opened a folder.")
        elbl.set_wrap(True)
        elbl.set_xalign(0.0)
        empty_exp.append(elbl)
        open_fld_btn = Gtk.Button(label="Open Folder")
        open_fld_btn.add_css_class("suggested-action")
        open_fld_btn.connect("clicked", lambda *_: self.prompt_open_folder())
        empty_exp.append(open_fld_btn)
        self.explorer_stack.add_named(empty_exp, "empty")

        # Tree Explorer state
        tree_scroll = Gtk.ScrolledWindow()
        tree_scroll.set_vexpand(True)
        self.tree_list_view = Gtk.ListView()
        self.tree_list_view.connect("activate", self._on_tree_activate)
        tree_scroll.set_child(self.tree_list_view)
        self.explorer_stack.add_named(tree_scroll, "tree")

        exp_box.append(self.explorer_stack)
        self.sidebar_stack.add_named(exp_box, "explorer")

        # Project-wide Search Sidebar view
        srch_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        srch_lbl = Gtk.Label(label="SEARCH")
        srch_lbl.set_xalign(0.0)
        srch_lbl.add_css_class("sidebar-header")
        srch_box.append(srch_lbl)

        self.ws_search_entry = Gtk.SearchEntry()
        self.ws_search_entry.set_placeholder_text("Search across files...")
        self.ws_search_entry.set_margin_start(10)
        self.ws_search_entry.set_margin_end(10)
        self.ws_search_entry.connect("activate", lambda *_: self.run_workspace_search())
        self.ws_search_entry.connect("search-changed", lambda *_: self.run_workspace_search())
        srch_box.append(self.ws_search_entry)

        self.ws_search_status = Gtk.Label(label="")
        self.ws_search_status.set_xalign(0.0)
        self.ws_search_status.set_margin_start(12)
        self.ws_search_status.add_css_class("dim-label")
        srch_box.append(self.ws_search_status)

        srch_scroll = Gtk.ScrolledWindow()
        srch_scroll.set_vexpand(True)
        self.ws_search_list = Gtk.ListBox()
        self.ws_search_list.connect("row-activated", self._on_ws_search_activated)
        srch_scroll.set_child(self.ws_search_list)
        srch_box.append(srch_scroll)
        self.sidebar_stack.add_named(srch_box, "search")

        # Run & Debug Sidebar view
        dbg_sb = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        dbg_sb_lbl = Gtk.Label(label="RUN AND DEBUG")
        dbg_sb_lbl.set_xalign(0.0)
        dbg_sb_lbl.add_css_class("sidebar-header")
        dbg_sb.append(dbg_sb_lbl)

        dbg_actions = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        dbg_actions.set_margin_start(12)
        dbg_actions.set_margin_end(12)
        b_run = Gtk.Button(label="Run Current File (F5)")
        b_run.add_css_class("suggested-action")
        b_run.connect("clicked", lambda *_: self.run_current())
        dbg_actions.append(b_run)
        b_proj = Gtk.Button(label="Run Project (vyom.toml)")
        b_proj.connect("clicked", lambda *_: self.run_project())
        dbg_actions.append(b_proj)
        b_test = Gtk.Button(label="Run Tests (vyom test)")
        b_test.connect("clicked", lambda *_: self.run_project_tests())
        dbg_actions.append(b_test)
        b_dbg = Gtk.Button(label="Start Debugging (Shift+F5)")
        b_dbg.connect("clicked", lambda *_: self.start_debug())
        dbg_actions.append(b_dbg)
        b_bp = Gtk.Button(label="Toggle Breakpoint (F9)")
        b_bp.connect("clicked", lambda *_: self.toggle_breakpoint_current())
        dbg_actions.append(b_bp)
        dbg_sb.append(dbg_actions)
        self.sidebar_stack.add_named(dbg_sb, "debug")

        self.sidebar_box.append(self.sidebar_stack)
        self.main_paned.set_start_child(self.sidebar_box)
        self.main_paned.set_resize_start_child(False)
        self.main_paned.set_shrink_start_child(False)
        self.main_paned.set_shrink_end_child(False)

        # Right vertical split: Editor | Bottom Panel
        self.right_paned = Gtk.Paned(orientation=Gtk.Orientation.VERTICAL)
        self.right_paned.set_position(540)
        self.right_paned.set_shrink_start_child(False)
        self.right_paned.set_shrink_end_child(False)
        self.main_paned.set_end_child(self.right_paned)

        editor_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.tab_view = Adw.TabView()
        self.tab_view.connect("notify::selected-page", self._on_tab_selected)
        self.tab_view.connect("close-page", self._on_tab_close)

        self.tab_bar = Adw.TabBar()
        self.tab_bar.set_view(self.tab_view)
        self.tab_bar.set_autohide(False)
        editor_col.append(self.tab_bar)

        # Breadcrumbs bar
        self.breadcrumbs_lbl = Gtk.Label(label="")
        self.breadcrumbs_lbl.set_xalign(0.0)
        self.breadcrumbs_lbl.add_css_class("breadcrumbs-bar")
        editor_col.append(self.breadcrumbs_lbl)

        # Find & Replace Bar
        self.find_revealer = Gtk.Revealer()
        fr_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        fr_box.add_css_class("find-bar")

        find_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        self.find_entry = Gtk.SearchEntry()
        self.find_entry.set_placeholder_text("Find in file...")
        self.find_entry.set_hexpand(True)
        self.find_entry.connect("search-changed", self._on_find_changed)
        self.find_entry.connect("activate", lambda *_: self.find_next())
        find_row.append(self.find_entry)

        for icon, tip, cb in (
            ("go-up-symbolic", "Previous Match", lambda *_: self.find_prev()),
            ("go-down-symbolic", "Next Match", lambda *_: self.find_next()),
        ):
            b = Gtk.Button(icon_name=icon)
            b.set_tooltip_text(tip)
            b.connect("clicked", cb)
            find_row.append(b)

        close_find = Gtk.Button(icon_name="window-close-symbolic")
        close_find.add_css_class("flat")
        close_find.connect("clicked", lambda *_: self.toggle_find_bar(False))
        find_row.append(close_find)
        fr_box.append(find_row)

        self.replace_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        self.replace_entry = Gtk.Entry()
        self.replace_entry.set_placeholder_text("Replace with...")
        self.replace_entry.set_hexpand(True)
        self.replace_row.append(self.replace_entry)
        rep_btn = Gtk.Button(label="Replace")
        rep_btn.connect("clicked", lambda *_: self.replace_one())
        self.replace_row.append(rep_btn)
        rep_all_btn = Gtk.Button(label="Replace All")
        rep_all_btn.connect("clicked", lambda *_: self.replace_all())
        self.replace_row.append(rep_all_btn)
        fr_box.append(self.replace_row)

        self.find_revealer.set_child(fr_box)
        editor_col.append(self.find_revealer)

        self.tab_view.set_vexpand(True)
        editor_col.append(self.tab_view)

        # Welcome / empty state when no tabs are open
        welcome = Adw.StatusPage()
        welcome.set_icon_name("text-x-script-symbolic")
        welcome.set_title("Vyom IDE")
        welcome.set_description("Open a file or folder to start coding.")
        welcome_btns = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        welcome_btns.set_halign(Gtk.Align.CENTER)
        for label, css, cb in (
            ("New File", "suggested-action", lambda *_: self.new_tab()),
            ("Open File", "", lambda *_: self.prompt_open_file()),
            ("Open Folder", "", lambda *_: self.prompt_open_folder()),
        ):
            wb = Gtk.Button(label=label)
            if css:
                wb.add_css_class(css)
            wb.connect("clicked", cb)
            welcome_btns.append(wb)
        welcome.set_child(welcome_btns)

        self.editor_stack = Gtk.Stack()
        self.editor_stack.set_vexpand(True)
        self.editor_stack.set_hexpand(True)
        self.editor_stack.add_named(welcome, "welcome")
        self.editor_stack.add_named(editor_col, "tabs")
        self.editor_stack.set_visible_child_name("welcome")
        self.right_paned.set_start_child(self.editor_stack)

        # Bottom panel (Problems | Output | Debugger)
        self.bottom_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.bottom_box.add_css_class("bottom-panel")
        self.bottom_box.set_size_request(-1, 140)

        panel_header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        panel_header.add_css_class("panel-header")
        self.panel_tab_btns: list[Gtk.Button] = []
        for idx, title in enumerate(("Problems", "Output", "Debugger")):
            pb = Gtk.Button(label=title)
            pb.add_css_class("flat")
            pb.add_css_class("panel-tab-btn")
            if idx == 1:
                pb.add_css_class("panel-tab-active")
            pb.connect("clicked", lambda _b, i=idx: self._select_bottom_tab(i))
            panel_header.append(pb)
            self.panel_tab_btns.append(pb)

        self.run_status_label = Gtk.Label(label="")
        self.run_status_label.set_xalign(1.0)
        self.run_status_label.set_hexpand(True)
        self.run_status_label.set_margin_end(8)
        panel_header.append(self.run_status_label)

        clear_btn = Gtk.Button(icon_name="edit-clear-all-symbolic")
        clear_btn.add_css_class("flat")
        clear_btn.set_tooltip_text("Clear Output")
        clear_btn.connect("clicked", lambda *_: self.output_buf.set_text(""))
        panel_header.append(clear_btn)

        close_panel_btn = Gtk.Button(icon_name="window-close-symbolic")
        close_panel_btn.add_css_class("flat")
        close_panel_btn.set_tooltip_text("Close Panel (Ctrl+J)")
        close_panel_btn.connect("clicked", lambda *_: self._set_panel_visible(False))
        panel_header.append(close_panel_btn)
        self.bottom_box.append(panel_header)

        self.bottom_stack = Gtk.Stack()
        self.bottom_stack.set_vexpand(True)

        # 0: Problems
        self.problems_list = Gtk.ListBox()
        self.problems_list.connect("row-activated", self._on_problem_activated)
        prob_scroll = Gtk.ScrolledWindow()
        prob_scroll.set_child(self.problems_list)
        self.bottom_stack.add_named(prob_scroll, "0")

        # 1: Output
        self.output_buf = Gtk.TextBuffer()
        self.output_err_tag = self.output_buf.create_tag("stderr", foreground="#f87171")
        self.output_meta_tag = self.output_buf.create_tag("meta", foreground="#60a5fa")
        self.output_view = Gtk.TextView.new_with_buffer(self.output_buf)
        self.output_view.set_editable(False)
        self.output_view.set_monospace(True)
        self.output_view.add_css_class("output-view")
        out_scroll = Gtk.ScrolledWindow()
        out_scroll.set_child(self.output_view)
        self.bottom_stack.add_named(out_scroll, "1")

        # 2: Debugger
        dbg_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        dbg_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        dbg_bar.add_css_class("dbg-toolbar")
        self.dbg_btns: list[Gtk.Button] = []
        for lbl, cmd, tip in (
            ("Continue (F5)", "c", "Continue execution"),
            ("Step Over (F10)", "n", "Step over"),
            ("Step Into (F11)", "s", "Step into"),
            ("Step Out (Shift+F11)", "o", "Step out"),
        ):
            b = Gtk.Button(label=lbl)
            b.set_tooltip_text(tip)
            b.set_sensitive(False)
            b.connect("clicked", lambda _b, c=cmd: self.send_debug_cmd(c))
            dbg_bar.append(b)
            self.dbg_btns.append(b)
        self.dbg_status_lbl = Gtk.Label(label="Not debugging")
        self.dbg_status_lbl.set_xalign(1.0)
        self.dbg_status_lbl.set_hexpand(True)
        dbg_bar.append(self.dbg_status_lbl)
        dbg_wrap.append(dbg_bar)

        dbg_split = Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL)
        dbg_split.set_vexpand(True)
        dbg_split.set_position(450)
        dbg_split.set_shrink_start_child(False)
        dbg_split.set_shrink_end_child(False)
        self.dbg_vars_buf = Gtk.TextBuffer()
        vars_tv = Gtk.TextView.new_with_buffer(self.dbg_vars_buf)
        vars_tv.set_editable(False)
        vars_tv.set_monospace(True)
        vars_tv.add_css_class("output-view")
        vars_sc = Gtk.ScrolledWindow()
        vars_sc.set_child(vars_tv)
        dbg_split.set_start_child(vars_sc)

        self.dbg_stack_buf = Gtk.TextBuffer()
        stack_tv = Gtk.TextView.new_with_buffer(self.dbg_stack_buf)
        stack_tv.set_editable(False)
        stack_tv.set_monospace(True)
        stack_tv.add_css_class("output-view")
        stack_sc = Gtk.ScrolledWindow()
        stack_sc.set_child(stack_tv)
        dbg_split.set_end_child(stack_sc)
        dbg_wrap.append(dbg_split)
        self.bottom_stack.add_named(dbg_wrap, "2")

        self.bottom_stack.set_visible_child_name("1")
        self.bottom_box.append(self.bottom_stack)
        self.right_paned.set_end_child(self.bottom_box)
        self.right_paned.set_resize_end_child(False)

        # VS Code-style Status Bar
        status_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        status_bar.add_css_class("vscode-statusbar")

        self.status_diag_btn = Gtk.Button(label="⊗ 0  ⚠ 0")
        self.status_diag_btn.add_css_class("flat")
        self.status_diag_btn.add_css_class("status-pill-btn")
        self.status_diag_btn.add_css_class("diag-ok")
        self.status_diag_btn.connect(
            "clicked", lambda *_: (self._set_panel_visible(True), self._select_bottom_tab(0))
        )
        status_bar.append(self.status_diag_btn)

        self.status_autosave = Gtk.Label(
            label=f"Auto Save: {'On' if self.auto_save else 'Off'}"
        )
        status_bar.append(self.status_autosave)

        self.status_file = Gtk.Label(label="")
        self.status_file.set_xalign(0.0)
        self.status_file.set_hexpand(True)
        self.status_file.set_ellipsize(3)
        status_bar.append(self.status_file)

        self.status_pos = Gtk.Label(label="Ln 1, Col 1")
        status_bar.append(self.status_pos)
        status_bar.append(Gtk.Label(label="Spaces: 4"))
        status_bar.append(Gtk.Label(label="UTF-8"))
        status_bar.append(Gtk.Label(label="LF"))
        status_bar.append(Gtk.Label(label="{ } Vyom"))
        root_box.append(status_bar)

    def open_command_center(self, prefix: str = ""):
        self.quick_entry.set_text(prefix)
        self.quick_popover.popup()
        self.quick_entry.grab_focus()
        if prefix:
            self.quick_entry.set_position(-1)
        self._refresh_quick_open()

    def _quick_commands(self) -> list[tuple[str, str, callable]]:
        return [
            ("> File: New File", "Ctrl+N", lambda: self.new_tab()),
            ("> File: Open File...", "Ctrl+O", lambda: self.prompt_open_file()),
            ("> File: Open Folder...", "Ctrl+Shift+O", lambda: self.prompt_open_folder()),
            ("> File: Save", "Ctrl+S", lambda: self.save_current()),
            ("> File: Toggle Auto Save", "", lambda: self.activate_action("auto-save", None)),
            ("> Run: Run File", "F5", lambda: self.run_current()),
            ("> Run: Run Project (vyom.toml)", "", lambda: self.run_project()),
            ("> Run: Run Project Tests", "", lambda: self.run_project_tests()),
            ("> Run: Start Debugging", "Shift+F5", lambda: self.start_debug()),
            ("> Edit: Format Code", "", lambda: self.format_current()),
            ("> Edit: Find", "Ctrl+F", lambda: self.toggle_find_bar(True, False)),
            ("> Edit: Replace", "Ctrl+H", lambda: self.toggle_find_bar(True, True)),
            ("> View: Toggle Sidebar", "Ctrl+B", lambda: self._set_sidebar_visible(not self.sidebar_box.get_visible())),
            ("> View: Toggle Bottom Panel", "Ctrl+J", lambda: self._set_panel_visible(not self.bottom_box.get_visible())),
        ]

    def _refresh_quick_open(self):
        while child := self.quick_list.get_first_child():
            self.quick_list.remove(child)

        text = self.quick_entry.get_text().strip()

        def add_row(title: str, subtitle: str, action_cb):
            row = Gtk.ListBoxRow()
            row._quick_cb = action_cb
            box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            box.set_margin_start(8)
            box.set_margin_end(8)
            box.set_margin_top(5)
            box.set_margin_bottom(5)
            l1 = Gtk.Label(label=title)
            l1.set_xalign(0.0)
            l1.set_hexpand(True)
            l1.set_ellipsize(3)
            box.append(l1)
            if subtitle:
                l2 = Gtk.Label(label=subtitle)
                l2.add_css_class("dim-label")
                box.append(l2)
            row.set_child(box)
            self.quick_list.append(row)

        if text.startswith(":"):
            num_str = text[1:].strip()
            if num_str.isdigit() and (tab := self.current_tab()):
                ln = int(num_str)
                add_row(f"Go to Line {ln}", tab.title(), lambda l=ln, t=tab: t.jump_to_line(l))
            else:
                add_row("Type a line number (e.g. :12)", "", lambda: None)
            return

        if text.startswith(">"):
            q = text[1:].strip().lower()
            for name, shortcut, cb in self._quick_commands():
                if not q or q in name.lower():
                    add_row(name, shortcut, cb)
            return

        q = text.lower()
        if not q:
            add_row("> Show and Run Commands", "Ctrl+Shift+P", lambda: self.open_command_center(">"))
            add_row(": Go to Line in Current File", ":line", lambda: self.open_command_center(":"))

        seen: set[Path] = set()
        for tab in self.tabs_by_page.values():
            if tab.path:
                seen.add(tab.path.resolve())
                if not q or q in tab.path.name.lower():
                    add_row(tab.path.name, "open", lambda p=tab.path: self.open_file(p))

        if self.workspace_dir:
            count = 0
            for root, dirs, files in os.walk(self.workspace_dir):
                dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not d.startswith("."))
                for fname in sorted(files):
                    if not fname.endswith(".vyom"):
                        continue
                    p = (Path(root) / fname).resolve()
                    if p in seen:
                        continue
                    rel = str(p.relative_to(self.workspace_dir.resolve()))
                    if not q or q in rel.lower():
                        add_row(fname, rel, lambda fp=p: self.open_file(fp))
                        count += 1
                        if count >= 35:
                            return

    def _on_quick_row_activated(self, _lb, row):
        cb = getattr(row, "_quick_cb", None)
        self.quick_popover.popdown()
        if cb:
            cb()

    def _activate_first_quick_item(self):
        if first := self.quick_list.get_row_at_index(0):
            self._on_quick_row_activated(self.quick_list, first)

    def _select_bottom_tab(self, idx: int):
        self.bottom_stack.set_visible_child_name(str(idx))
        for i, b in enumerate(self.panel_tab_btns):
            if i == idx:
                b.add_css_class("panel-tab-active")
            else:
                b.remove_css_class("panel-tab-active")

    def _switch_sidebar(self, name: str):
        if self.sidebar_box.get_visible() and self.sidebar_stack.get_visible_child_name() == name:
            self._set_sidebar_visible(False)
            return
        self._set_sidebar_visible(True)
        self.sidebar_stack.set_visible_child_name(name)
        for btn, key in (
            (self.act_explorer_btn, "explorer"),
            (self.act_search_btn, "search"),
            (self.act_debug_btn, "debug"),
        ):
            if key == name:
                btn.add_css_class("activity-btn-active")
            else:
                btn.remove_css_class("activity-btn-active")

    def focus_sidebar_search(self):
        self._set_sidebar_visible(True)
        self.sidebar_stack.set_visible_child_name("search")
        for btn, key in (
            (self.act_explorer_btn, "explorer"),
            (self.act_search_btn, "search"),
            (self.act_debug_btn, "debug"),
        ):
            if key == "search":
                btn.add_css_class("activity-btn-active")
            else:
                btn.remove_css_class("activity-btn-active")
        self.ws_search_entry.grab_focus()

    def run_workspace_search(self):
        while child := self.ws_search_list.get_first_child():
            self.ws_search_list.remove(child)
        if self.workspace_dir is None:
            self.ws_search_status.set_text("Open a folder first to search.")
            return
        query = self.ws_search_entry.get_text().strip()
        if not query:
            self.ws_search_status.set_text("")
            return
        q_low = query.lower()
        hits = 0
        files_hit = 0
        for root, dirs, files in os.walk(self.workspace_dir):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not d.startswith("."))
            for fname in sorted(files):
                if not fname.endswith(".vyom"):
                    continue
                p = Path(root) / fname
                try:
                    file_matched = False
                    for idx, line in enumerate(p.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                        if q_low in line.lower():
                            if not file_matched:
                                files_hit += 1
                                file_matched = True
                            rel = p.relative_to(self.workspace_dir)
                            row = Gtk.ListBoxRow()
                            row._search_target = (p, idx)
                            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1)
                            box.set_margin_start(10)
                            box.set_margin_end(8)
                            box.set_margin_top(4)
                            box.set_margin_bottom(4)
                            l_file = Gtk.Label(label=f"{rel}:{idx}")
                            l_file.set_xalign(0.0)
                            l_file.set_ellipsize(3)
                            l_snip = Gtk.Label(label=line.strip()[:100])
                            l_snip.set_xalign(0.0)
                            l_snip.set_ellipsize(3)
                            l_snip.add_css_class("dim-label")
                            box.append(l_file)
                            box.append(l_snip)
                            row.set_child(box)
                            self.ws_search_list.append(row)
                            hits += 1
                            if hits >= 200:
                                self.ws_search_status.set_text(f"{hits}+ results in {files_hit} files")
                                return
                except Exception:
                    pass
        self.ws_search_status.set_text(f"{hits} result(s) in {files_hit} file(s)")

    def _on_ws_search_activated(self, _lb, row):
        target = getattr(row, "_search_target", None)
        if target:
            self.open_file(target[0], target[1])

    def _set_sidebar_visible(self, visible: bool):
        self.sidebar_box.set_visible(visible)
        if self.tb_sidebar_btn.get_active() != visible:
            self.tb_sidebar_btn.set_active(visible)

    def _set_panel_visible(self, visible: bool):
        self.bottom_box.set_visible(visible)
        if self.tb_panel_btn.get_active() != visible:
            self.tb_panel_btn.set_active(visible)

    def _bind_shortcuts(self):
        ctrl = Gtk.EventControllerKey()
        ctrl.connect("key-pressed", self._on_key_pressed)
        self.add_controller(ctrl)

    def _on_key_pressed(self, _ctrl, keyval, _keycode, state):
        is_ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        is_shift = bool(state & Gdk.ModifierType.SHIFT_MASK)

        if keyval == Gdk.KEY_F5:
            if is_shift:
                self.start_debug()
            elif self.debug_proc and self.debug_proc.poll() is None:
                self.send_debug_cmd("c")
            else:
                self.run_current()
            return True
        if keyval == Gdk.KEY_F9:
            self.toggle_breakpoint_current()
            return True
        if keyval == Gdk.KEY_F10 and self.debug_proc:
            self.send_debug_cmd("n")
            return True
        if keyval == Gdk.KEY_F11 and self.debug_proc:
            self.send_debug_cmd("o" if is_shift else "s")
            return True
        if keyval == Gdk.KEY_F12:
            if tab := self.current_tab():
                it = tab.buffer.get_iter_at_mark(tab.buffer.get_insert())
                self.goto_definition_at(tab, it.get_line(), it.get_line_offset())
            return True
        if is_ctrl and is_shift and keyval in (Gdk.KEY_F, Gdk.KEY_f):
            self.focus_sidebar_search()
            return True
        if is_ctrl and is_shift and keyval in (Gdk.KEY_P, Gdk.KEY_p):
            self.open_command_center(">")
            return True
        if is_ctrl and keyval in (Gdk.KEY_P, Gdk.KEY_p):
            self.open_command_center("")
            return True
        if is_ctrl and keyval == Gdk.KEY_r:
            self.run_current()
            return True
        if is_ctrl and keyval == Gdk.KEY_j:
            self._set_panel_visible(not self.bottom_box.get_visible())
            return True
        if is_ctrl and keyval == Gdk.KEY_w:
            self.close_current_tab()
            return True
        if is_ctrl and keyval == Gdk.KEY_q:
            self.close()
            return True
        if is_ctrl and keyval == Gdk.KEY_slash:
            if tab := self.current_tab():
                tab.toggle_comment()
            return True
        if is_ctrl and keyval == Gdk.KEY_h:
            self.toggle_find_bar(True, show_replace=True)
            return True
        if is_ctrl and keyval == Gdk.KEY_f:
            self.toggle_find_bar(True, show_replace=False)
            return True
        if is_ctrl and is_shift and keyval in (Gdk.KEY_O, Gdk.KEY_o):
            self.prompt_open_folder()
            return True
        if is_ctrl and keyval == Gdk.KEY_s:
            self.save_current()
            return True
        if is_ctrl and keyval == Gdk.KEY_o:
            self.prompt_open_file()
            return True
        if is_ctrl and keyval == Gdk.KEY_n:
            self.new_tab()
            return True
        if is_ctrl and keyval == Gdk.KEY_b:
            self._set_sidebar_visible(not self.sidebar_box.get_visible())
            return True
        if keyval == Gdk.KEY_Escape and self.find_revealer.get_reveal_child():
            self.toggle_find_bar(False)
            return True
        if is_ctrl and keyval in (Gdk.KEY_plus, Gdk.KEY_equal):
            if tab := self.current_tab():
                tab.zoom(1.0)
            return True
        if is_ctrl and keyval == Gdk.KEY_minus:
            if tab := self.current_tab():
                tab.zoom(-1.0)
            return True
        return False

    def current_tab(self) -> EditorTab | None:
        page = self.tab_view.get_selected_page()
        return self.tabs_by_page.get(page) if page else None

    def _sync_editor_stack(self):
        if self.tab_view.get_n_pages() > 0:
            self.editor_stack.set_visible_child_name("tabs")
        else:
            self.editor_stack.set_visible_child_name("welcome")
            self.breadcrumbs_lbl.set_text("")
            self.status_file.set_text("")
            self.status_pos.set_text("")

    def new_tab(self, path: Path | None = None, content: str | None = None):
        if content is None:
            content = 'fn main() {\n    show("Hello, Vyom!");\n}\n'
        tab = EditorTab(self, path, content)
        page = self.tab_view.append(tab.container)
        tab.page = page
        page.set_title(tab.title())
        if path is not None:
            page.set_tooltip(str(path))
        self.tabs_by_page[page] = tab
        self.tab_view.set_selected_page(page)
        self._sync_editor_stack()
        tab.view.grab_focus()
        self.update_statusbar_for_tab(tab)
        self.lsp.did_open_or_change(tab.uri(), content)
        return tab

    def open_file(self, path: Path, line: int | None = None, col: int = 0):
        resolved = path.resolve()
        for page, tab in self.tabs_by_page.items():
            if tab.path and tab.path.resolve() == resolved:
                self.tab_view.set_selected_page(page)
                if line is not None:
                    tab.jump_to_line(line, col)
                else:
                    tab.view.grab_focus()
                return tab
        content = (
            resolved.read_text(encoding="utf-8", errors="replace")
            if resolved.is_file()
            else 'fn main() {\n    show("Hello, Vyom!");\n}\n'
        )
        tab = self.new_tab(resolved, content)
        if not resolved.is_file():
            tab.dirty = True
            tab.page.set_title(tab.title())
        if line is not None:
            tab.jump_to_line(line, col)
        return tab

    def goto_definition_at(self, tab: EditorTab, line: int, col: int):
        loc = self.lsp.definition(tab.uri(), line, col)
        if not loc:
            return
        uri, target_line, target_col = loc
        if uri == tab.uri():
            tab.jump_to_line(target_line, target_col)
        elif uri.startswith("file://"):
            p = Path(uri.removeprefix("file://"))
            if p.is_file():
                self.open_file(p, target_line, target_col)

    def _on_lsp_diagnostics(self, uri: str, diags: list[dict]):
        tab = self.current_tab()
        if not tab or tab.uri() != uri:
            return False

        while child := self.problems_list.get_first_child():
            self.problems_list.remove(child)

        err_lines: list[int] = []
        for d in diags:
            line_1 = int(d.get("range", {}).get("start", {}).get("line", 0)) + 1
            msg = d.get("message", "Error")
            err_lines.append(line_1)
            row = Gtk.ListBoxRow()
            row._diag_line = line_1
            lbl = Gtk.Label(label=f"Line {line_1}: {msg}")
            lbl.set_xalign(0.0)
            lbl.set_wrap(True)
            lbl.set_margin_start(10)
            lbl.set_margin_end(10)
            lbl.set_margin_top(6)
            lbl.set_margin_bottom(6)
            row.set_child(lbl)
            self.problems_list.append(row)

        tab.set_diagnostics(err_lines)
        if not diags:
            self.status_diag_btn.set_label("⊗ 0  ⚠ 0")
            self.status_diag_btn.remove_css_class("diag-err")
            self.status_diag_btn.add_css_class("diag-ok")
        else:
            self.status_diag_btn.set_label(f"⊗ {len(diags)}  ⚠ 0")
            self.status_diag_btn.remove_css_class("diag-ok")
            self.status_diag_btn.add_css_class("diag-err")
        return False

    def prompt_open_file(self):
        dialog = Gtk.FileDialog(title="Open Vyom File")
        flt = Gtk.FileFilter()
        flt.set_name("Vyom files (*.vyom)")
        flt.add_pattern("*.vyom")
        filters = Gio.ListStore.new(Gtk.FileFilter)
        filters.append(flt)
        dialog.set_filters(filters)
        dialog.set_initial_folder(Gio.File.new_for_path(str(self.workspace_dir or Path.home())))

        def on_done(dlg, res):
            try:
                gfile = dlg.open_finish(res)
                if gfile and gfile.get_path():
                    self.open_file(Path(gfile.get_path()))
            except GLib.Error:
                pass

        dialog.open(self, None, on_done)

    def prompt_open_folder(self):
        dialog = Gtk.FileDialog(title="Open Workspace Folder")
        dialog.set_initial_folder(Gio.File.new_for_path(str(self.workspace_dir or Path.home())))

        def on_done(dlg, res):
            try:
                gfile = dlg.select_folder_finish(res)
                if gfile and gfile.get_path():
                    self.workspace_dir = Path(gfile.get_path())
                    self.workspace_pill.set_label(self.workspace_dir.name)
                    self.refresh_file_tree()
                    if tab := self.current_tab():
                        self.update_statusbar_for_tab(tab)
            except GLib.Error:
                pass

        dialog.select_folder(self, None, on_done)

    def save_current(self, on_saved=None):
        tab = self.current_tab()
        if not tab:
            return
        if tab.path is None:
            dialog = Gtk.FileDialog(title="Save Vyom File")
            dialog.set_initial_folder(Gio.File.new_for_path(str(self.workspace_dir or Path.home())))
            dialog.set_initial_name("main.vyom")

            def on_done(dlg, res):
                try:
                    gfile = dlg.save_finish(res)
                    if gfile and gfile.get_path():
                        tab.path = Path(gfile.get_path())
                        self._write_tab(tab)
                        self.refresh_file_tree()
                        if on_saved:
                            on_saved()
                except GLib.Error:
                    pass

            dialog.save(self, None, on_done)
        else:
            self._write_tab(tab)
            if on_saved:
                on_saved()

    def _write_tab(self, tab: EditorTab):
        assert tab.path is not None
        tab.path.parent.mkdir(parents=True, exist_ok=True)
        tab.path.write_text(tab.get_text(), encoding="utf-8")
        tab.dirty = False
        tab.buffer.set_modified(False)
        if tab.page:
            tab.page.set_title(tab.title())
            tab.page.set_tooltip(str(tab.path))
        self.update_statusbar_for_tab(tab)
        self.lsp.did_open_or_change(tab.uri(), tab.get_text())

    def format_current(self):
        tab = self.current_tab()
        if not tab:
            return
        src = tab.get_text()
        try:
            proc = subprocess.run(
                [self.vyom_bin, "fmt", "--stdin"],
                input=src, text=True, capture_output=True, timeout=5,
            )
            if proc.returncode == 0 and proc.stdout != src:
                tab.set_text_preserve_cursor(proc.stdout)
                self.run_status_label.set_text("Formatted with vyom fmt")
            elif proc.returncode != 0:
                self._append_output(proc.stderr or "Format failed\n", is_err=True)
        except Exception as e:
            self._append_output(f"Format error: {e}\n", is_err=True)

    def run_current(self):
        tab = self.current_tab()
        if not tab:
            return
        self.stop_all()
        self._set_panel_visible(True)
        self._select_bottom_tab(1)  # Output
        self.output_buf.set_text("")
        label = str(tab.path) if tab.path else tab.untitled_name
        self._append_output(f"▶ Running {label}...\n", is_meta=True)
        self.run_status_label.set_text("Running...")
        self.stop_btn.set_sensitive(True)

        src = tab.get_text()
        cwd = str(tab.path.parent if tab.path else (self.workspace_dir or Path.home()))

        def worker():
            t0 = time.monotonic()
            try:
                proc = subprocess.Popen(
                    [self.vyom_bin, "--stdin"],
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE, text=True, cwd=cwd,
                )
                self.running_proc = proc
                stdout, stderr = proc.communicate(input=src)
                elapsed_ms = (time.monotonic() - t0) * 1000.0
                GLib.idle_add(self._on_run_finished, proc.returncode, stdout, stderr, elapsed_ms)
            except Exception as e:
                GLib.idle_add(self._on_run_finished, -1, "", str(e), 0.0)

        threading.Thread(target=worker, daemon=True).start()

    def _run_cli_subcommand(self, args: list[str], title: str):
        self.stop_all()
        self._set_panel_visible(True)
        self._select_bottom_tab(1)
        self.output_buf.set_text("")
        self._append_output(f"▶ {title}...\n", is_meta=True)
        self.run_status_label.set_text("Running...")
        self.stop_btn.set_sensitive(True)
        cwd = str(self.workspace_dir or Path.home())

        def worker():
            t0 = time.monotonic()
            try:
                proc = subprocess.Popen(
                    [self.vyom_bin] + args,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                    cwd=cwd,
                )
                self.running_proc = proc
                stdout, stderr = proc.communicate()
                elapsed_ms = (time.monotonic() - t0) * 1000.0
                GLib.idle_add(self._on_run_finished, proc.returncode, stdout, stderr, elapsed_ms)
            except Exception as e:
                GLib.idle_add(self._on_run_finished, -1, "", str(e), 0.0)

        threading.Thread(target=worker, daemon=True).start()

    def run_project(self):
        self._run_cli_subcommand(["run"], "Running project (vyom.toml)")

    def run_project_tests(self):
        self._run_cli_subcommand(["test"], "Running project tests (vyom test)")

    def _on_run_finished(self, code: int, stdout: str, stderr: str, elapsed_ms: float):
        self.running_proc = None
        self.stop_btn.set_sensitive(self.debug_proc is not None)
        if stdout:
            self._append_output(stdout)
        if stderr:
            self._append_output(stderr, is_err=True)
        status = f"Exited with code {code} ({elapsed_ms:.1f} ms)"
        self.run_status_label.set_text(status)
        self._append_output(f"\n■ {status}\n", is_meta=True)
        return False

    # --- Step-Through Debugger ---
    def toggle_breakpoint_current(self):
        tab = self.current_tab()
        if not tab:
            return
        it = tab.buffer.get_iter_at_mark(tab.buffer.get_insert())
        ln = it.get_line() + 1
        if ln in tab.breakpoints:
            tab.breakpoints.remove(ln)
            self.send_debug_cmd(f"rb {ln}", unpause=False)
        else:
            tab.breakpoints.add(ln)
            self.send_debug_cmd(f"b {ln}", unpause=False)
        tab.refresh_breakpoint_tags()

    def start_debug(self):
        tab = self.current_tab()
        if not tab:
            return
        self.stop_all()

        temp_path: Path | None = None
        if tab.path and not tab.dirty:
            target = tab.path
        else:
            fd, tmp = tempfile.mkstemp(suffix=".vyom", prefix="vyom_dbg_")
            os.close(fd)
            temp_path = Path(tmp)
            temp_path.write_text(tab.get_text(), encoding="utf-8")
            target = temp_path

        self.debug_tab = tab
        self._set_panel_visible(True)
        self._select_bottom_tab(2)  # Debugger
        self.output_buf.set_text("")
        self._append_output(f"🐞 Debugging {tab.path or tab.untitled_name}...\n", is_meta=True)
        self.dbg_status_lbl.set_text("Starting debugger...")
        self.stop_btn.set_sensitive(True)

        cmd = [self.vyom_bin, "debug", str(target)]
        if tab.breakpoints:
            cmd += ["--bp", ",".join(str(b) for b in sorted(tab.breakpoints))]
        else:
            cmd.append("--stop-on-entry")

        cwd = str(tab.path.parent if tab.path else (self.workspace_dir or Path.home()))

        def worker():
            try:
                proc = subprocess.Popen(
                    cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE, text=True, bufsize=1, cwd=cwd,
                )
                self.debug_proc = proc
                assert proc.stdout
                for line in proc.stdout:
                    if line.startswith(DBG_PREFIX):
                        payload = json.loads(line[len(DBG_PREFIX):])
                        GLib.idle_add(self._on_debug_event, payload)
                    else:
                        GLib.idle_add(self._append_output, line)
                stderr = proc.stderr.read() if proc.stderr else ""
                code = proc.wait()
                GLib.idle_add(self._on_debug_finished, code, stderr, temp_path)
            except Exception as e:
                GLib.idle_add(self._on_debug_finished, -1, str(e), temp_path)

        threading.Thread(target=worker, daemon=True).start()

    def _on_debug_event(self, ev: dict):
        if ev.get("event") == "paused":
            ln = int(ev.get("line", 1))
            if self.debug_tab:
                self.debug_tab.set_debug_line(ln)
            self.dbg_status_lbl.set_text(f"Paused at line {ln}")
            for b in self.dbg_btns:
                b.set_sensitive(True)

            vars_lines = ["=== Locals ==="]
            for k, v in sorted(ev.get("locals", {}).items()):
                vars_lines.append(f"  {k} = {v}")
            vars_lines.append("\n=== Globals ===")
            for k, v in sorted(ev.get("globals", {}).items()):
                vars_lines.append(f"  {k} = {v}")
            self.dbg_vars_buf.set_text("\n".join(vars_lines))

            stack_lines = ["=== Call Stack ==="]
            for i, frame in enumerate(ev.get("stack", [])):
                stack_lines.append(f"  #{i}: {frame.strip('\"')}")
            self.dbg_stack_buf.set_text("\n".join(stack_lines))
        return False

    def send_debug_cmd(self, cmd: str, unpause: bool = True):
        if self.debug_proc and self.debug_proc.poll() is None and self.debug_proc.stdin:
            try:
                self.debug_proc.stdin.write(cmd + "\n")
                self.debug_proc.stdin.flush()
                if unpause:
                    for b in self.dbg_btns:
                        b.set_sensitive(False)
                    self.dbg_status_lbl.set_text("Running...")
                    if self.debug_tab:
                        self.debug_tab.set_debug_line(None)
            except Exception:
                pass

    def _on_debug_finished(self, code: int, stderr: str, temp_path: Path | None):
        if temp_path and temp_path.exists():
            temp_path.unlink(missing_ok=True)
        if self.debug_tab:
            self.debug_tab.set_debug_line(None)
        self.debug_proc = None
        self.debug_tab = None
        for b in self.dbg_btns:
            b.set_sensitive(False)
        self.stop_btn.set_sensitive(self.running_proc is not None)
        if stderr:
            self._append_output(stderr, is_err=True)
        self.dbg_status_lbl.set_text(f"Finished (exit {code})")
        return False

    def stop_all(self):
        if self.running_proc and self.running_proc.poll() is None:
            self.running_proc.terminate()
            self.run_status_label.set_text("Stopped")
        if self.debug_proc and self.debug_proc.poll() is None:
            self.send_debug_cmd("q")
            self.debug_proc.terminate()

    def _append_output(self, text: str, is_err: bool = False, is_meta: bool = False):
        end = self.output_buf.get_end_iter()
        if is_err:
            self.output_buf.insert_with_tags(end, text, self.output_err_tag)
        elif is_meta:
            self.output_buf.insert_with_tags(end, text, self.output_meta_tag)
        else:
            self.output_buf.insert(end, text)
        mark = self.output_buf.get_insert()
        self.output_buf.place_cursor(self.output_buf.get_end_iter())
        self.output_view.scroll_mark_onscreen(mark)
        return False

    # --- VS Code Expandable Folder Tree ---
    def _populate_dir_store(self, dir_path: Path) -> Gio.ListStore:
        store = Gio.ListStore.new(FileNode)
        try:
            entries = sorted(
                dir_path.iterdir(),
                key=lambda p: (not p.is_dir(), p.name.lower()),
            )
            for p in entries:
                if p.name in SKIP_DIRS or p.name.startswith("."):
                    continue
                store.append(FileNode(p, p.is_dir()))
        except Exception:
            pass
        return store

    def _create_child_model(self, item: FileNode) -> Gio.ListModel | None:
        if item.is_dir:
            return self._populate_dir_store(item.path)
        return None

    def refresh_file_tree(self):
        if self.workspace_dir is None:
            self.explorer_stack.set_visible_child_name("empty")
            return

        self.explorer_stack.set_visible_child_name("tree")
        root_store = self._populate_dir_store(self.workspace_dir)
        tree_model = Gtk.TreeListModel.new(root_store, False, False, self._create_child_model)
        selection = Gtk.SingleSelection.new(tree_model)

        factory = Gtk.SignalListItemFactory()
        factory.connect("setup", self._on_tree_setup)
        factory.connect("bind", self._on_tree_bind)

        self.tree_list_view.set_model(selection)
        self.tree_list_view.set_factory(factory)

    def _on_tree_setup(self, _factory, list_item):
        expander = Gtk.TreeExpander()
        expander.set_hexpand(True)
        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        box.set_hexpand(True)
        box.add_css_class("tree-row")
        icon = Gtk.Image()
        lbl = Gtk.Label()
        lbl.set_xalign(0.0)
        lbl.set_hexpand(True)
        lbl.set_ellipsize(3)
        box.append(icon)
        box.append(lbl)
        expander.set_child(box)
        list_item.set_child(expander)

        rclick = Gtk.GestureClick()
        rclick.set_button(3)
        rclick.connect("pressed", self._on_tree_rclick, list_item)
        expander.add_controller(rclick)

    def _on_tree_bind(self, _factory, list_item):
        expander = list_item.get_child()
        row = list_item.get_item()
        node: FileNode = row.get_item()
        expander.set_list_row(row)
        box = expander.get_child()
        icon = box.get_first_child()
        lbl = icon.get_next_sibling()
        icon.set_from_icon_name("folder-symbolic" if node.is_dir else "text-x-script-symbolic")
        lbl.set_text(node.path.name)

    def _on_tree_activate(self, list_view, pos):
        row = list_view.get_model().get_item(pos)
        node: FileNode = row.get_item()
        if node.is_dir:
            row.set_expanded(not row.get_expanded())
        else:
            self.open_file(node.path)

    def _on_tree_rclick(self, _gesture, _n, _x, _y, list_item):
        row = list_item.get_item()
        if not row:
            return
        node: FileNode = row.get_item()
        path = node.path
        target_dir = path if node.is_dir else path.parent

        pop = Gtk.Popover()
        pop.set_parent(list_item.get_child())
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        for label, fn in (
            ("New File Here...", lambda: self.prompt_new_file(target_dir)),
            ("New Folder Here...", lambda: self.prompt_new_folder(target_dir)),
            ("Rename...", lambda: self.prompt_rename_file(path)),
            ("Delete", lambda: self.prompt_delete_file(path)),
        ):
            b = Gtk.Button(label=label)
            b.add_css_class("flat")
            b.connect("clicked", lambda _b, cb=fn, p=pop: (p.popdown(), cb()))
            box.append(b)
        pop.set_child(box)
        pop.popup()

    def _prompt_text(self, title: str, initial: str, on_ok):
        dlg = Adw.AlertDialog.new(title, "")
        entry = Gtk.Entry()
        entry.set_text(initial)
        dlg.set_extra_child(entry)
        dlg.add_response("cancel", "Cancel")
        dlg.add_response("ok", "Confirm")
        dlg.set_response_appearance("ok", Adw.ResponseAppearance.SUGGESTED)
        dlg.connect("response", lambda _d, resp: on_ok(entry.get_text().strip()) if resp == "ok" else None)
        dlg.present(self)

    def prompt_new_file(self, base_dir: Path | None):
        if base_dir is None:
            self.new_tab()
            return

        def create(name: str):
            if not name:
                return
            if not name.endswith(".vyom"):
                name += ".vyom"
            target = base_dir / name
            target.parent.mkdir(parents=True, exist_ok=True)
            if not target.exists():
                target.write_text('fn main() {\n    show("Hello, Vyom!");\n}\n', encoding="utf-8")
            self.refresh_file_tree()
            self.open_file(target)

        self._prompt_text("New Vyom File", "script.vyom", create)

    def prompt_new_folder(self, base_dir: Path | None):
        if base_dir is None:
            self.prompt_open_folder()
            return

        def create(name: str):
            if name:
                (base_dir / name).mkdir(parents=True, exist_ok=True)
                self.refresh_file_tree()

        self._prompt_text("New Folder", "src", create)

    def prompt_rename_file(self, path: Path):
        def rename(new_name: str):
            if not new_name:
                return
            target = path.parent / new_name
            if target == path:
                return
            path.rename(target)
            for page, tab in list(self.tabs_by_page.items()):
                if tab.path and tab.path.resolve() == path.resolve():
                    tab.path = target
                    page.set_title(tab.title())
                    page.set_tooltip(str(target))
            self.refresh_file_tree()

        self._prompt_text(f"Rename {path.name}", path.name, rename)

    def prompt_delete_file(self, path: Path):
        dlg = Adw.AlertDialog.new("Delete?", f"Permanently delete '{path.name}'?")
        dlg.add_response("cancel", "Cancel")
        dlg.add_response("delete", "Delete")
        dlg.set_response_appearance("delete", Adw.ResponseAppearance.DESTRUCTIVE)

        def on_resp(_d, resp):
            if resp == "delete":
                if path.is_dir():
                    shutil.rmtree(path, ignore_errors=True)
                else:
                    path.unlink(missing_ok=True)
                for page, tab in list(self.tabs_by_page.items()):
                    if tab.path and tab.path.resolve() == path.resolve():
                        tab.dirty = False
                        self.tabs_by_page.pop(page, None)
                        self.tab_view.close_page(page)
                self.refresh_file_tree()

        dlg.choose(self, None, on_resp)

    def _on_problem_activated(self, _listbox, row):
        line_no = getattr(row, "_diag_line", None)
        if line_no and (tab := self.current_tab()):
            tab.jump_to_line(line_no)

    def _on_tab_selected(self, _tv, _pspec):
        if tab := self.current_tab():
            self.update_statusbar_for_tab(tab)
            self.lsp.did_open_or_change(tab.uri(), tab.get_text())
            if self.find_revealer.get_reveal_child():
                tab.search_settings.set_search_text(self.find_entry.get_text())

    def _on_tab_close(self, tab_view, page):
        tab = self.tabs_by_page.get(page)
        if not tab or not tab.dirty:
            self.tabs_by_page.pop(page, None)
            tab_view.close_page_finish(page, True)
            GLib.idle_add(self._sync_editor_stack)
            return True

        dlg = Adw.AlertDialog.new(
            "Save changes?",
            f"'{tab.path.name if tab.path else tab.untitled_name}' has unsaved changes.",
        )
        dlg.add_response("cancel", "Cancel")
        dlg.add_response("discard", "Discard")
        dlg.add_response("save", "Save")
        dlg.set_response_appearance("discard", Adw.ResponseAppearance.DESTRUCTIVE)
        dlg.set_response_appearance("save", Adw.ResponseAppearance.SUGGESTED)

        def on_resp(dialog, res):
            choice = dialog.choose_finish(res)
            if choice == "save":
                self.tab_view.set_selected_page(page)
                self.save_current(
                    on_saved=lambda: (
                        self.tabs_by_page.pop(page, None),
                        tab_view.close_page_finish(page, True),
                        GLib.idle_add(self._sync_editor_stack),
                    )
                )
            elif choice == "discard":
                self.tabs_by_page.pop(page, None)
                tab_view.close_page_finish(page, True)
                GLib.idle_add(self._sync_editor_stack)
            else:
                tab_view.close_page_finish(page, False)

        dlg.choose(self, None, on_resp)
        return True

    # --- Session Persistence ---
    def _load_session(self) -> dict:
        try:
            if SESSION_PATH.is_file():
                return json.loads(SESSION_PATH.read_text(encoding="utf-8"))
        except Exception:
            pass
        return {}

    def _save_session(self):
        try:
            SESSION_PATH.parent.mkdir(parents=True, exist_ok=True)
            data = {
                "main_paned": self.main_paned.get_position(),
                "right_paned": self.right_paned.get_position(),
                "sidebar_visible": self.sidebar_box.get_visible(),
                "panel_visible": self.bottom_box.get_visible(),
                "auto_save": self.auto_save,
            }
            SESSION_PATH.write_text(json.dumps(data, indent=2), encoding="utf-8")
        except Exception:
            pass

    def _on_close_request(self, _win):
        dirty_tabs = [t for t in self.tabs_by_page.values() if t.dirty]
        if not dirty_tabs:
            self._save_session()
            self.stop_all()
            self.lsp.stop()
            return False

        dlg = Adw.AlertDialog.new(
            "Unsaved changes",
            f"{len(dirty_tabs)} file(s) have unsaved changes. Quit anyway?",
        )
        dlg.add_response("cancel", "Cancel")
        dlg.add_response("quit", "Discard & Quit")
        dlg.set_response_appearance("quit", Adw.ResponseAppearance.DESTRUCTIVE)

        def on_resp(dialog, res):
            if dialog.choose_finish(res) == "quit":
                for t in dirty_tabs:
                    t.dirty = False
                self._save_session()
                self.stop_all()
                self.lsp.stop()
                self.close()

        dlg.choose(self, None, on_resp)
        return True

    # --- Find & Replace ---
    def toggle_find_bar(self, show: bool, show_replace: bool = False):
        self.find_revealer.set_reveal_child(show)
        self.replace_row.set_visible(show_replace)
        if show:
            self.find_entry.grab_focus()
            if tab := self.current_tab():
                tab.search_settings.set_search_text(self.find_entry.get_text())
        elif tab := self.current_tab():
            tab.search_settings.set_search_text("")
            tab.view.grab_focus()

    def _on_find_changed(self, entry):
        if tab := self.current_tab():
            tab.search_settings.set_search_text(entry.get_text())

    def find_next(self):
        tab = self.current_tab()
        if not tab:
            return
        it = tab.buffer.get_iter_at_mark(tab.buffer.get_insert())
        ok, m_start, m_end, _wrapped = tab.search_context.forward(it)
        if ok:
            tab.buffer.select_range(m_start, m_end)
            tab.view.scroll_to_iter(m_start, 0.2, False, 0.0, 0.5)

    def find_prev(self):
        tab = self.current_tab()
        if not tab:
            return
        it = tab.buffer.get_iter_at_mark(tab.buffer.get_selection_bound())
        ok, m_start, m_end, _wrapped = tab.search_context.backward(it)
        if ok:
            tab.buffer.select_range(m_start, m_end)
            tab.view.scroll_to_iter(m_start, 0.2, False, 0.0, 0.5)

    def replace_one(self):
        tab = self.current_tab()
        if not tab:
            return
        rep = self.replace_entry.get_text()
        if tab.buffer.get_has_selection():
            s, e = tab.buffer.get_selection_bounds()
            tab.search_context.replace(s, e, rep, len(rep.encode("utf-8")))
        self.find_next()

    def replace_all(self):
        tab = self.current_tab()
        if not tab:
            return
        rep = self.replace_entry.get_text()
        tab.search_context.replace_all(rep, len(rep.encode("utf-8")))

    def update_statusbar_for_tab(self, tab: EditorTab):
        if tab != self.current_tab():
            return
        it = tab.buffer.get_iter_at_mark(tab.buffer.get_insert())
        self.status_pos.set_text(f"Ln {it.get_line() + 1}, Col {it.get_line_offset() + 1}")
        self.status_file.set_text(str(tab.path) if tab.path else tab.untitled_name)
        if tab.path and self.workspace_dir:
            try:
                rel = tab.path.resolve().relative_to(self.workspace_dir.resolve())
                self.breadcrumbs_lbl.set_text(" › ".join(rel.parts))
                return
            except ValueError:
                pass
        self.breadcrumbs_lbl.set_text(tab.path.name if tab.path else tab.untitled_name)


class VyomIdeApp(Adw.Application):
    def __init__(self, initial_target: str | None):
        super().__init__(
            application_id="dev.vyom.IDE",
            flags=Gio.ApplicationFlags.NON_UNIQUE,
        )
        self.initial_target = initial_target

    def do_activate(self):
        Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode())
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )
        win = VyomIdeWindow(self, self.initial_target)
        win.present()


def main():
    target = sys.argv[1] if len(sys.argv) > 1 else None
    app = VyomIdeApp(target)
    raise SystemExit(app.run([]))


if __name__ == "__main__":
    main()
