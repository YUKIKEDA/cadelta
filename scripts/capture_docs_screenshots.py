#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Capture real WebGL GUI screenshots of the built cadelta viewer for docs/ja/_images/.

Uses the locally installed Chromium / Google Chrome / Microsoft Edge via Chrome
DevTools Protocol (CDP) with Python standard library only (zero extra pip deps).

Usage:
    just docs-screenshots
    # or manually after `just viewer-build`:
    python scripts/capture_docs_screenshots.py
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VIEWER_DIST = ROOT / "viewer" / "dist"
OUT_DIR = ROOT / "docs" / "ja" / "_images"


def find_browser(explicit: str | None) -> str:
    """Locate a Chromium-based browser executable (Chrome / Edge / Chromium)."""
    if explicit:
        return explicit

    candidates = [
        "msedge",
        "chrome",
        "google-chrome",
        "chromium",
        "chromium-browser",
    ]
    for name in candidates:
        found = shutil.which(name)
        if found:
            return found

    win_paths = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ]
    mac_paths = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ]
    for path in win_paths + mac_paths:
        if Path(path).is_file():
            return path

    raise SystemExit(
        "Error: Chromium / Google Chrome / Microsoft Edge が見つかりません。"
        " --browser <path> で実行ファイルを指定してください。"
    )


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


class SimpleCDP:
    """Minimal RFC 6455 WebSocket client for Chrome DevTools Protocol."""

    def __init__(self, ws_url: str) -> None:
        if not ws_url.startswith("ws://"):
            raise ValueError(f"Unexpected WebSocket URL: {ws_url}")
        rest = ws_url[5:]
        host_port, path = rest.split("/", 1)
        host, port = host_port.split(":")
        self.sock = socket.create_connection((host, int(port)), timeout=20)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (
            f"GET /{path} HTTP/1.1\r\n"
            f"Host: {host_port}\r\n"
            f"Upgrade: websocket\r\n"
            f"Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            f"Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            buf += self.sock.recv(4096)
        self.extra = buf.split(b"\r\n\r\n", 1)[1]
        self.next_id = 1

    def _recv_exact(self, n: int) -> bytes:
        while len(self.extra) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError("WebSocket closed")
            self.extra += chunk
        out, self.extra = self.extra[:n], self.extra[n:]
        return out

    def _send_frame(self, opcode: int, data: bytes) -> None:
        mask = os.urandom(4)
        header = bytearray([0x80 | opcode])
        n = len(data)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126)
            header.extend(struct.pack("!H", n))
        else:
            header.append(0x80 | 127)
            header.extend(struct.pack("!Q", n))
        header.extend(mask)
        masked = bytearray(data)
        for i in range(n):
            masked[i] ^= mask[i % 4]
        self.sock.sendall(bytes(header) + bytes(masked))

    def _read_text(self) -> str:
        while True:
            hdr = self._recv_exact(2)
            opcode = hdr[0] & 0x0F
            masked = hdr[1] & 0x80
            length = hdr[1] & 0x7F
            if length == 126:
                length = struct.unpack("!H", self._recv_exact(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", self._recv_exact(8))[0]
            mask = self._recv_exact(4) if masked else b""
            payload = bytearray(self._recv_exact(length))
            if masked:
                for i in range(length):
                    payload[i] ^= mask[i % 4]
            if opcode == 1:
                return payload.decode("utf-8")
            if opcode == 9:  # Ping -> Pong
                self._send_frame(10, bytes(payload))

    def call(self, method: str, params: dict | None = None) -> dict:
        cid = self.next_id
        self.next_id += 1
        msg = json.dumps({"id": cid, "method": method, "params": params or {}}).encode()
        self._send_frame(1, msg)
        while True:
            resp = json.loads(self._read_text())
            if resp.get("id") == cid:
                if "error" in resp:
                    raise RuntimeError(f"CDP error on {method}: {resp['error']}")
                return resp.get("result", {})

    def eval_js(self, expr: str):
        res = self.call("Runtime.evaluate", {"expression": expr, "returnByValue": True})
        if "exceptionDetails" in res:
            raise RuntimeError(f"JS exception: {res['exceptionDetails']}")
        return res.get("result", {}).get("value")

    def screenshot(self, path: Path) -> None:
        res = self.call("Page.captureScreenshot", {"format": "png"})
        path.write_bytes(base64.b64decode(res["data"]))
        print(f"Captured: {path.relative_to(ROOT)}")

    def close(self) -> None:
        self.sock.close()


def wait_for_faces(cdp: SimpleCDP, timeout_s: float = 15.0) -> None:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        count = cdp.eval_js("document.querySelectorAll('.face-row').length")
        if isinstance(count, int) and count > 0:
            time.sleep(0.8)  # allow WebGL frame & damping settle
            return
        time.sleep(0.25)
    raise RuntimeError("Timed out waiting for viewer sample to load (.face-row count remained 0)")


def main() -> int:
    parser = argparse.ArgumentParser(description="Capture cadelta GUI screenshots for docs.")
    parser.add_argument("--browser", help="Path to Chromium/Chrome/Edge executable")
    parser.add_argument("--width", type=int, default=1440)
    parser.add_argument("--height", type=int, default=860)
    args = parser.parse_args()

    if not (VIEWER_DIST / "index.html").is_file():
        raise SystemExit(
            "Error: viewer/dist/ が存在しません。先に `just viewer-build` を実行してください。"
        )

    browser = find_browser(args.browser)
    http_port = pick_free_port()
    cdp_port = pick_free_port()
    OUT_DIR.mkdir(parents=True, exist_ok=True)

    srv = subprocess.Popen(
        [
            sys.executable,
            "-m",
            "http.server",
            str(http_port),
            "--bind",
            "127.0.0.1",
            "--directory",
            str(VIEWER_DIST),
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.4)

    chrome_cmd = [
        browser,
        "--headless=new",
        "--enable-webgl",
        "--ignore-gpu-blocklist",
        "--use-gl=angle",
        "--use-angle=swiftshader",
        "--enable-unsafe-swiftshader",
        f"--window-size={args.width},{args.height}",
        f"--remote-debugging-port={cdp_port}",
        f"http://127.0.0.1:{http_port}/",
    ]
    if os.name != "nt":
        chrome_cmd.insert(2, "--no-sandbox")

    proc = subprocess.Popen(chrome_cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    try:
        ws_url = None
        for _ in range(40):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json", timeout=2) as r:
                    tabs = json.loads(r.read())
                for t in tabs:
                    if t.get("type") == "page" and "webSocketDebuggerUrl" in t:
                        ws_url = t["webSocketDebuggerUrl"]
                        break
                if ws_url:
                    break
            except Exception:
                time.sleep(0.25)
        if not ws_url:
            raise RuntimeError("Failed to connect to browser DevTools endpoint")

        cdp = SimpleCDP(ws_url)
        try:
            cdp.call("Page.enable")
            cdp.call("Runtime.enable")
            cdp.call(
                "Emulation.setDeviceMetricsOverride",
                {
                    "width": args.width,
                    "height": args.height,
                    "deviceScaleFactor": 1,
                    "mobile": False,
                },
            )

            # 1. Assembly sample (Overlay)
            wait_for_faces(cdp)
            cdp.screenshot(OUT_DIR / "viewer-overlay-asm.png")

            # 2. Assembly sample (Side-by-Side)
            cdp.eval_js(
                "Array.from(document.querySelectorAll('button'))"
                ".find(b => b.textContent?.includes('左右比較'))?.click()"
            )
            time.sleep(0.8)
            cdp.screenshot(OUT_DIR / "viewer-side-by-side.png")

            # 3. Plate sample (Overlay + select Modified face)
            cdp.eval_js(
                "Array.from(document.querySelectorAll('button'))"
                ".find(b => b.textContent?.includes('重ね合わせ'))?.click()"
            )
            cdp.eval_js(
                "Array.from(document.querySelectorAll('button'))"
                ".find(b => b.textContent?.includes('プレート例'))?.click()"
            )
            wait_for_faces(cdp)
            cdp.eval_js(
                "Array.from(document.querySelectorAll('.face-row'))"
                ".find(r => r.textContent?.includes('形状変更'))?.click()"
            )
            time.sleep(1.0)
            cdp.screenshot(OUT_DIR / "viewer-overlay-plate.png")
        finally:
            cdp.close()
    finally:
        for child in (proc, srv):
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=5)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
