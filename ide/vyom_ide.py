#!/usr/bin/env python3
"""Vyom Desktop IDE — GTK4 + Libadwaita + GtkSourceView 5."""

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
    background-color: #161822;
    color: #e2e8f0;
}
headerbar {
    background-color: #1c1f2e;
    border-bottom: 1px solid #2b3048;
    min-height: 44px;
}
.sidebar-panel {
    background-color: #191c28;
    border-right: 1px solid #2b3048;
}
.sidebar-header {
    padding: 8px 10px;
    font-weight: 700;
    font-size: 11px;
    letter-spacing: 0.08em;
    color: #94a3b8;
}
.file-row {
    padding: 5px 10px;
    border-radius: 6px;
    margin: 1px 6px;
}
.file-row:hover {
    background-color: #252a3d;
}
.editor-view {
    font-family: "JetBrains Mono", "Fira Code", "Cascadia Code", "DejaVu Sans Mono", monospace;
    font-size: 11.5pt;
}
.minimap {
    background-color: #141722;
    border-left: 1px solid #23283d;
}
.output-view {
    font-family: "JetBrains Mono", "Fira Code", "DejaVu Sans Mono", monospace;
    font-size: 10.5pt;
    background-color: #11131c;
    color: #cbd5e1;
    padding: 8px;
}
.bottom-panel {
    background-color: #141722;
    border-top: 1px solid #2b3048;
}
.statusbar {
    background-color: #1b1e2d;
    border-top: 1px solid #2b3048;
    padding: 4px 12px;
    font-size: 12px;
    color: #94a3b8;
}
.diag-ok {
    color: #4ade80;
    font-weight: 600;
}
.diag-err {
    color: #f87171;
    font-weight: 600;
}
.find-bar {
    background-color: #1e2233;
    border-bottom: 1px solid #2b3048;
    padding: 6px 10px;
}
.dbg-toolbar {
    background-color: #1b1e2d;
    border-bottom: 1px solid #2b3048;
    padding: 4px 8px;
}
tabbar tab {
    min-height: 34px;
}
.ide-menubar {
    background-color: #191c28;
    border-bottom: 1px solid #2b3048;
    padding: 2px 8px;
}
.ide-menu-btn {
    padding: 4px 10px;
    border-radius: 5px;
    font-weight: 500;
}
"""

SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", ".venv", "venv"}
LINE_RE = re.compile(r"(?:line|Line)\s+(\d+)")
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
            lsp_items = self.window.lsp.completion(
                tab.uri(), it.get_line(), it.get_line_offset()
            )
            for item in lsp_items:
                lbl = item.get("label", "")
                if lbl and lbl not in seen and lbl.startswith(word):
                    seen.add(lbl)
                    items.append((lbl, item.get("detail", "")))

            # Also include local identifiers from current file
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

        self.error_tag = self.buffer.create_tag(
            "diag-error", underline=4, background="#3b1820"
        )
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
        self.view.set_has_tooltip(True)
        self.view.connect("query-tooltip", self._on_query_tooltip)

        completion = self.view.get_completion()
        completion.add_provider(window.completion_provider)

        # Auto-close pairs & Ctrl+Click definition
        key_ctrl = Gtk.EventControllerKey()
        key_ctrl.connect("key-pressed", self._on_view_key_pressed)
        self.view.add_controller(key_ctrl)

        click_ctrl = Gtk.GestureClick()
        click_ctrl.set_button(1)
        click_ctrl.connect("pressed", self._on_view_clicked)
        self.view.add_controller(click_ctrl)

        self.font_css_provider = Gtk.CssProvider()
        self.view.get_style_context().add_provider(
            self.font_css_provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1
        )
        self.apply_font_size()

        self.scrolled = Gtk.ScrolledWindow()
        self.scrolled.set_hexpand(True)
        self.scrolled.set_vexpand(True)
        self.scrolled.set_child(self.view)

        self.minimap = GtkSource.Map()
        self.minimap.set_view(self.view)
        self.minimap.add_css_class("minimap")
        self.minimap.set_size_request(95, -1)

        self.container = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        self.container.append(self.scrolled)
        self.container.append(self.minimap)

        self.search_settings = GtkSource.SearchSettings()
        self.search_settings.set_wrap_around(True)
        self.search_context = GtkSource.SearchContext.new(
            self.buffer, self.search_settings
        )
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
        mark = self.buffer.get_insert()
        it = self.buffer.get_iter_at_mark(mark)
        line = it.get_line()
        col = it.get_line_offset()
        self.buffer.begin_user_action()
        start, end = self.buffer.get_bounds()
        self.buffer.delete(start, end)
        self.buffer.insert(self.buffer.get_start_iter(), new_text)
        self.buffer.end_user_action()
        line_count = self.buffer.get_line_count()
        target_line = min(line, max(0, line_count - 1))
        ok, target_it = self.buffer.get_iter_at_line_offset(target_line, 0)
        if ok:
            target_it.set_line_offset(min(col, target_it.get_chars_in_line()))
            self.buffer.place_cursor(target_it)

    def apply_font_size(self):
        self.font_css_provider.load_from_data(
            f"textview {{ font-size: {self.font_pt:.1f}pt; }}".encode()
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
            start_ln = s_it.get_line()
            end_ln = e_it.get_line()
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

        # Skip over closing char if already ahead of cursor
        if ch in (")", "}", "]", '"', "'"):
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            if it.get_char() == ch:
                it.forward_char()
                self.buffer.place_cursor(it)
                return True

        # Auto-close pair
        if ch in PAIRS and not self.buffer.get_has_selection():
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            nxt = it.get_char()
            if not nxt.isalnum() and nxt != "_":
                closing = PAIRS[ch]
                self.buffer.begin_user_action()
                self.buffer.insert(it, ch + closing)
                self.buffer.end_user_action()
                cur = self.buffer.get_iter_at_mark(self.buffer.get_insert())
                cur.backward_char()
                self.buffer.place_cursor(cur)
                return True

        # Backspace removes empty pair
        if keyval == Gdk.KEY_BackSpace and not self.buffer.get_has_selection():
            it = self.buffer.get_iter_at_mark(self.buffer.get_insert())
            nxt = it.get_char()
            prev_it = it.copy()
            if prev_it.backward_char():
                prev_ch = prev_it.get_char()
                if PAIRS.get(prev_ch) == nxt:
                    del_end = it.copy()
                    del_end.forward_char()
                    self.buffer.begin_user_action()
                    self.buffer.delete(prev_it, del_end)
                    self.buffer.end_user_action()
                    return True
        return False

    def _on_view_clicked(self, gesture, _n_press, x, y):
        state = gesture.get_current_event_state()
        if state & Gdk.ModifierType.CONTROL_MASK:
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
    """Main Vyom IDE window."""

    def __init__(self, app: Adw.Application, initial_target: str | None):
        super().__init__(application=app, title="Vyom IDE")
        self.set_default_size(1360, 860)

        self.vyom_bin = find_vyom_bin()
        self.vyom_lang, self.style_scheme = self._init_gtksource()
        self.lsp = LspClient(self.vyom_bin, self._on_lsp_diagnostics)
        self.completion_provider = VyomCompletionProvider(self)

        self.tabs_by_page: dict[Adw.TabPage, EditorTab] = {}
        self.running_proc: subprocess.Popen | None = None
        self.debug_proc: subprocess.Popen | None = None
        self.debug_tab: EditorTab | None = None

        session = self._load_session() if not initial_target else {}
        self.auto_save: bool = bool(self._load_session().get("auto_save", False))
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
                self.sidebar_btn.set_active(bool(session["sidebar_visible"]))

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
        self.run_status_label.set_text(f"Auto Save: {'On' if enabled else 'Off'}")

    def _build_menubar(self) -> Gtk.Box:
        bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        bar.add_css_class("ide-menubar")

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

        help_menu = Gio.Menu()
        help_menu.append("Keyboard Shortcuts", "win.shortcuts")
        help_menu.append("About Vyom IDE", "win.about")

        for title, model in (("File", file_menu), ("Edit", edit_menu), ("Help", help_menu)):
            btn = Gtk.MenuButton(label=title, menu_model=model)
            btn.set_has_frame(False)
            btn.add_css_class("ide-menu-btn")
            bar.append(btn)

        return bar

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
            "Vyom IDE v1.0.0\nNative GTK4 + Libadwaita IDE for the Vyom programming language.",
        )
        dlg.add_response("ok", "Close")
        dlg.present(self)

    def _build_ui(self):
        root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.set_content(root_box)

        # HeaderBar
        header = Adw.HeaderBar()
        subtitle = str(self.workspace_dir) if self.workspace_dir else "No folder opened"
        self.title_widget = Adw.WindowTitle.new("Vyom IDE", subtitle)
        header.set_title_widget(self.title_widget)

        self.sidebar_btn = Gtk.ToggleButton(icon_name="sidebar-show-symbolic")
        self.sidebar_btn.set_active(True)
        self.sidebar_btn.set_tooltip_text("Toggle Explorer (Ctrl+B)")
        self.sidebar_btn.connect("toggled", self._on_toggle_sidebar)
        header.pack_start(self.sidebar_btn)

        for icon, tip, cb in (
            ("document-new-symbolic", "New File (Ctrl+N)", lambda *_: self.new_tab()),
            ("document-open-symbolic", "Open File (Ctrl+O)", lambda *_: self.prompt_open_file()),
            ("folder-open-symbolic", "Open Folder (Ctrl+Shift+O)", lambda *_: self.prompt_open_folder()),
            ("document-save-symbolic", "Save (Ctrl+S)", lambda *_: self.save_current()),
        ):
            btn = Gtk.Button(icon_name=icon)
            btn.set_tooltip_text(tip)
            btn.connect("clicked", cb)
            header.pack_start(btn)

        # Right side actions
        self.run_btn = Gtk.Button()
        run_box = Gtk.Box(spacing=6)
        run_box.append(Gtk.Image.new_from_icon_name("media-playback-start-symbolic"))
        run_box.append(Gtk.Label(label="Run"))
        self.run_btn.set_child(run_box)
        self.run_btn.add_css_class("suggested-action")
        self.run_btn.set_tooltip_text("Run Vyom File (F5 / Ctrl+R)")
        self.run_btn.connect("clicked", lambda *_: self.run_current())
        header.pack_end(self.run_btn)

        self.debug_btn = Gtk.Button(icon_name="system-run-symbolic")
        self.debug_btn.set_tooltip_text("Debug Vyom File (Shift+F5)")
        self.debug_btn.connect("clicked", lambda *_: self.start_debug())
        header.pack_end(self.debug_btn)

        self.bp_btn = Gtk.Button(icon_name="media-record-symbolic")
        self.bp_btn.set_tooltip_text("Toggle Breakpoint on Current Line (F9)")
        self.bp_btn.connect("clicked", lambda *_: self.toggle_breakpoint_current())
        header.pack_end(self.bp_btn)

        self.stop_btn = Gtk.Button(icon_name="media-playback-stop-symbolic")
        self.stop_btn.set_tooltip_text("Stop Running / Debugging")
        self.stop_btn.set_sensitive(False)
        self.stop_btn.add_css_class("destructive-action")
        self.stop_btn.connect("clicked", lambda *_: self.stop_all())
        header.pack_end(self.stop_btn)

        fmt_btn = Gtk.Button(icon_name="format-indent-more-symbolic")
        fmt_btn.set_tooltip_text("Format Code")
        fmt_btn.connect("clicked", lambda *_: self.format_current())
        header.pack_end(fmt_btn)

        find_btn = Gtk.Button(icon_name="edit-find-symbolic")
        find_btn.set_tooltip_text("Find / Replace (Ctrl+F / Ctrl+H)")
        find_btn.connect("clicked", lambda *_: self.toggle_find_bar(True))
        header.pack_end(find_btn)

        root_box.append(header)
        root_box.append(self._build_menubar())

        # Main horizontal split
        self.main_paned = Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL)
        self.main_paned.set_vexpand(True)
        self.main_paned.set_position(250)
        root_box.append(self.main_paned)

        # Sidebar
        self.sidebar_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.sidebar_box.add_css_class("sidebar-panel")
        self.sidebar_box.set_size_request(215, -1)

        sb_top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        sb_lbl = Gtk.Label(label="EXPLORER")
        sb_lbl.set_xalign(0.0)
        sb_lbl.set_hexpand(True)
        sb_lbl.add_css_class("sidebar-header")
        sb_top.append(sb_lbl)

        for icon, tip, cb in (
            ("document-new-symbolic", "New .vyom File in Workspace", lambda *_: self.prompt_new_file(self.workspace_dir)),
            ("folder-new-symbolic", "New Folder in Workspace", lambda *_: self.prompt_new_folder(self.workspace_dir)),
            ("view-refresh-symbolic", "Refresh Files", lambda *_: self.refresh_file_tree()),
        ):
            b = Gtk.Button(icon_name=icon)
            b.add_css_class("flat")
            b.set_tooltip_text(tip)
            b.connect("clicked", cb)
            sb_top.append(b)
        self.sidebar_box.append(sb_top)

        self.filter_entry = Gtk.SearchEntry()
        self.filter_entry.set_placeholder_text("Filter .vyom files...")
        self.filter_entry.set_margin_start(8)
        self.filter_entry.set_margin_end(8)
        self.filter_entry.set_margin_bottom(6)
        self.filter_entry.connect("search-changed", lambda *_: self.refresh_file_tree())
        self.sidebar_box.append(self.filter_entry)

        sb_scroll = Gtk.ScrolledWindow()
        sb_scroll.set_vexpand(True)
        self.file_list = Gtk.ListBox()
        self.file_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.file_list.connect("row-activated", self._on_file_row_activated)
        sb_scroll.set_child(self.file_list)
        self.sidebar_box.append(sb_scroll)

        self.main_paned.set_start_child(self.sidebar_box)
        self.main_paned.set_resize_start_child(False)

        # Right vertical split
        self.right_paned = Gtk.Paned(orientation=Gtk.Orientation.VERTICAL)
        self.right_paned.set_position(540)
        self.main_paned.set_end_child(self.right_paned)

        editor_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.tab_view = Adw.TabView()
        self.tab_view.connect("notify::selected-page", self._on_tab_selected)
        self.tab_view.connect("close-page", self._on_tab_close)

        self.tab_bar = Adw.TabBar()
        self.tab_bar.set_view(self.tab_view)
        self.tab_bar.set_autohide(False)
        editor_col.append(self.tab_bar)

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
        self.editor_stack.add_named(welcome, "welcome")
        self.editor_stack.add_named(editor_col, "tabs")
        self.editor_stack.set_visible_child_name("welcome")
        self.right_paned.set_start_child(self.editor_stack)

        # Bottom panel
        bottom_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        bottom_box.add_css_class("bottom-panel")
        self.bottom_notebook = Gtk.Notebook()
        self.bottom_notebook.set_vexpand(True)

        # 0: Output tab
        out_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        out_toolbar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        out_toolbar.set_margin_start(8)
        out_toolbar.set_margin_end(8)
        out_toolbar.set_margin_top(4)
        out_toolbar.set_margin_bottom(4)
        self.run_status_label = Gtk.Label(label="Ready")
        self.run_status_label.set_xalign(0.0)
        self.run_status_label.set_hexpand(True)
        out_toolbar.append(self.run_status_label)
        clear_out = Gtk.Button(label="Clear")
        clear_out.add_css_class("flat")
        clear_out.connect("clicked", lambda *_: self.output_buf.set_text(""))
        out_toolbar.append(clear_out)
        out_wrap.append(out_toolbar)

        self.output_buf = Gtk.TextBuffer()
        self.output_err_tag = self.output_buf.create_tag("stderr", foreground="#f87171")
        self.output_meta_tag = self.output_buf.create_tag("meta", foreground="#60a5fa")
        self.output_view = Gtk.TextView.new_with_buffer(self.output_buf)
        self.output_view.set_editable(False)
        self.output_view.set_monospace(True)
        self.output_view.add_css_class("output-view")
        out_scroll = Gtk.ScrolledWindow()
        out_scroll.set_vexpand(True)
        out_scroll.set_child(self.output_view)
        out_wrap.append(out_scroll)
        self.bottom_notebook.append_page(out_wrap, Gtk.Label(label="Output"))

        # 1: Problems tab
        self.problems_list = Gtk.ListBox()
        self.problems_list.connect("row-activated", self._on_problem_activated)
        prob_scroll = Gtk.ScrolledWindow()
        prob_scroll.set_vexpand(True)
        prob_scroll.set_child(self.problems_list)
        self.bottom_notebook.append_page(prob_scroll, Gtk.Label(label="Problems"))

        # 2: Debugger tab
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
        self.bottom_notebook.append_page(dbg_wrap, Gtk.Label(label="Debugger"))

        bottom_box.append(self.bottom_notebook)
        self.right_paned.set_end_child(bottom_box)
        self.right_paned.set_resize_end_child(False)

        # Status bar
        status_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
        status_bar.add_css_class("statusbar")
        self.status_file = Gtk.Label(label="")
        self.status_file.set_xalign(0.0)
        self.status_file.set_hexpand(True)
        self.status_file.set_ellipsize(3)
        status_bar.append(self.status_file)

        self.status_diag = Gtk.Label(label="✓ 0 problems")
        self.status_diag.add_css_class("diag-ok")
        status_bar.append(self.status_diag)

        self.status_pos = Gtk.Label(label="Ln 1, Col 1")
        status_bar.append(self.status_pos)

        status_bar.append(Gtk.Label(label="Vyom • UTF-8"))
        root_box.append(status_bar)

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
        if is_ctrl and keyval == Gdk.KEY_r:
            self.run_current()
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
            self.sidebar_btn.set_active(not self.sidebar_btn.get_active())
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
            self.status_file.set_text("")
            self.status_pos.set_text("")

    def new_tab(self, path: Path | None = None, content: str | None = None):
        if content is None:
            content = 'fn main() {\n    print("Hello, Vyom!");\n}\n'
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
        if resolved.is_file():
            content = resolved.read_text(encoding="utf-8", errors="replace")
        else:
            content = 'fn main() {\n    print("Hello, Vyom!");\n}\n'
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
            self.status_diag.set_text("✓ 0 problems")
            self.status_diag.remove_css_class("diag-err")
            self.status_diag.add_css_class("diag-ok")
        else:
            first_msg = diags[0].get("message", "Error").splitlines()[0]
            self.status_diag.set_text(f"✕ {len(diags)} problem(s): {first_msg[:50]}")
            self.status_diag.remove_css_class("diag-ok")
            self.status_diag.add_css_class("diag-err")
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
                    self.title_widget.set_subtitle(str(self.workspace_dir))
                    self.refresh_file_tree()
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
                input=src,
                text=True,
                capture_output=True,
                timeout=5,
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

        self.bottom_notebook.set_current_page(0)
        self.output_buf.set_text("")
        label = str(tab.path) if tab.path else tab.untitled_name
        self._append_output(f"▶ Running {label}...\n", is_meta=True)
        self.run_status_label.set_text("Running...")
        self.stop_btn.set_sensitive(True)

        src = tab.get_text()
        cmd = [self.vyom_bin, "--stdin"]
        cwd = str(tab.path.parent if tab.path else (self.workspace_dir or Path.home()))

        def worker():
            t0 = time.monotonic()
            try:
                proc = subprocess.Popen(
                    cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE, text=True, cwd=cwd,
                )
                self.running_proc = proc
                stdout, stderr = proc.communicate(input=src)
                elapsed_ms = (time.monotonic() - t0) * 1000.0
                GLib.idle_add(self._on_run_finished, proc.returncode, stdout, stderr, elapsed_ms)
            except Exception as e:
                GLib.idle_add(self._on_run_finished, -1, "", str(e), 0.0)

        threading.Thread(target=worker, daemon=True).start()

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
        self.bottom_notebook.set_current_page(2)  # Debugger tab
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

    # --- Sidebar Explorer & File Operations ---
    def refresh_file_tree(self):
        while child := self.file_list.get_first_child():
            self.file_list.remove(child)

        if self.workspace_dir is None:
            row = Gtk.ListBoxRow()
            row.set_selectable(False)
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            box.set_margin_top(20)
            box.set_margin_start(12)
            box.set_margin_end(12)
            lbl = Gtk.Label(label="No folder opened")
            lbl.add_css_class("dim-label")
            box.append(lbl)
            btn = Gtk.Button(label="Open Folder")
            btn.add_css_class("suggested-action")
            btn.connect("clicked", lambda *_: self.prompt_open_folder())
            box.append(btn)
            row.set_child(box)
            self.file_list.append(row)
            return

        query = self.filter_entry.get_text().strip().lower()
        found: list[Path] = []
        for root, dirs, files in os.walk(self.workspace_dir):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not d.startswith("."))
            for fname in sorted(files):
                if fname.endswith(".vyom"):
                    p = Path(root) / fname
                    rel = str(p.relative_to(self.workspace_dir))
                    if not query or query in rel.lower():
                        found.append(p)
                    if len(found) >= 300:
                        break
            if len(found) >= 300:
                break

        for p in found:
            rel = str(p.relative_to(self.workspace_dir))
            row = Gtk.ListBoxRow()
            row._file_path = p
            box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            box.add_css_class("file-row")
            box.append(Gtk.Image.new_from_icon_name("text-x-script-symbolic"))
            lbl = Gtk.Label(label=rel)
            lbl.set_xalign(0.0)
            lbl.set_ellipsize(3)
            box.append(lbl)
            row.set_child(box)

            rclick = Gtk.GestureClick()
            rclick.set_button(3)
            rclick.connect("pressed", self._on_file_row_rclick, p, row)
            row.add_controller(rclick)

            self.file_list.append(row)

    def _on_file_row_rclick(self, _gesture, _n, x, y, path: Path, row: Gtk.Widget):
        pop = Gtk.Popover()
        pop.set_parent(row)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        box.set_margin_top(4)
        box.set_margin_bottom(4)
        box.set_margin_start(4)
        box.set_margin_end(4)

        for label, fn in (
            ("New File Here...", lambda: self.prompt_new_file(path.parent)),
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
                target.write_text('fn main() {\n    print("Hello, Vyom!");\n}\n', encoding="utf-8")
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
        dlg = Adw.AlertDialog.new("Delete file?", f"Permanently delete '{path.name}'?")
        dlg.add_response("cancel", "Cancel")
        dlg.add_response("delete", "Delete")
        dlg.set_response_appearance("delete", Adw.ResponseAppearance.DESTRUCTIVE)

        def on_resp(_d, resp):
            if resp == "delete":
                path.unlink(missing_ok=True)
                for page, tab in list(self.tabs_by_page.items()):
                    if tab.path and tab.path.resolve() == path.resolve():
                        tab.dirty = False
                        self.tabs_by_page.pop(page, None)
                        self.tab_view.close_page(page)
                self.refresh_file_tree()

        dlg.choose(self, None, on_resp)

    def _on_file_row_activated(self, _listbox, row):
        path = getattr(row, "_file_path", None)
        if path:
            self.open_file(path)

    def _on_problem_activated(self, _listbox, row):
        line_no = getattr(row, "_diag_line", None)
        if line_no and (tab := self.current_tab()):
            tab.jump_to_line(line_no)

    def _on_toggle_sidebar(self, btn):
        self.sidebar_box.set_visible(btn.get_active())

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
            cur = self.current_tab()
            data = {
                "workspace_dir": str(self.workspace_dir) if self.workspace_dir else None,
                "open_files": [str(t.path) for t in self.tabs_by_page.values() if t.path],
                "active_file": str(cur.path) if cur and cur.path else None,
                "main_paned": self.main_paned.get_position(),
                "right_paned": self.right_paned.get_position(),
                "sidebar_visible": self.sidebar_btn.get_active(),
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
