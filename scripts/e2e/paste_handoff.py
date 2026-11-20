"""桌面端 E2E：#1441 粘贴交接（Windows / pywinauto）。

覆盖三条用户可见行为：
  1. 搜索框内回车只交还焦点，不触发粘贴
  2. 第二次回车把条目粘贴到最后聚焦的外部应用，并隐藏面板
  3. 目标应用消失时，粘贴明确失败：面板保持可见、剪贴板内容保留、界面给出错误文案

前置条件（仅 Windows）：
  - Python 3.10，`pip install pywinauto`
  - 被测实例使用默认快捷键或通过 --hotkey 指定；搜索框是否自动聚焦不影响本脚本
  - debug 构建通过 devUrl 加载前端，先跑 `pnpm dev:vite` 再启动 `target/debug/EcoPaste.exe`

用法：
  py scripts/e2e/paste_handoff.py --pid <EcoPaste 进程号> [--hotkey "%c"]
  py scripts/e2e/paste_handoff.py --exe src-tauri/target/debug/EcoPaste.exe
"""

import argparse
import subprocess
import sys
import time

from pywinauto import Application
from pywinauto.clipboard import GetData
from pywinauto.keyboard import send_keys

results = []


def check(name, ok, detail=""):
    results.append((name, ok, detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def reader_pid(args):
    if args.pid:
        return args.pid
    proc = subprocess.Popen([args.exe])
    time.sleep(6)
    return proc.pid


def panel(pid):
    app = Application(backend="uia").connect(process=pid, timeout=5)
    for w in app.windows():
        if w.class_name() == "Tauri Window" and w.is_visible():
            return w
    return None


def panel_visible(pid):
    return panel(pid) is not None


def search(win):
    for c in win.descendants(control_type="Edit"):
        return c
    raise RuntimeError("search box not found")


def items(win):
    return [c.window_text() for c in win.descendants(control_type="ListItem")]


def start_target():
    proc = subprocess.Popen(["notepad.exe"])
    time.sleep(2)
    app = Application(backend="uia").connect(process=proc.pid, timeout=10)
    for w in app.windows():
        if w.class_name() == "Notepad" and w.is_visible():
            return proc.pid, w
    raise RuntimeError("target window not found")


def target(pid):
    app = Application(backend="uia").connect(process=pid, timeout=10)
    for w in app.windows():
        if w.class_name() == "Notepad" and w.is_visible():
            return w
    raise RuntimeError("target window not found")


def target_text(win):
    for c in win.descendants(control_type="Edit"):
        try:
            return (c.get_value() or "").strip()
        except Exception:
            # window_text() would return the control's accessible name, not the content.
            return ""
    return ""


def type_query(win, token):
    box = search(win)
    box.click_input()
    time.sleep(0.4)
    send_keys(token, with_spaces=True)
    time.sleep(0.5)
    try:
        typed = (search(win).get_value() or "").strip()
    except Exception:
        typed = token
    if typed != token:
        send_keys("^a{DEL}")
        time.sleep(0.2)
        send_keys(token, with_spaces=True)
    for _ in range(10):
        if any(token in item for item in items(win)):
            return True
        time.sleep(0.2)
    return False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--pid", type=int, help="running EcoPaste process id")
    parser.add_argument("--exe", help="EcoPaste executable to start")
    parser.add_argument("--hotkey", default="%c", help='pywinauto key spec, default Alt+C ("%%c")')
    args = parser.parse_args()

    pid = reader_pid(args)
    token = "PASTE-E2E-" + str(int(time.time()))[-6:]
    target_pid, tgt = start_target()

    try:
        # seed one history item, then empty the destination
        tgt.set_focus()
        time.sleep(0.4)
        for c in tgt.descendants(control_type="Edit"):
            c.click_input()
            break
        send_keys("^a{DEL}")
        send_keys(token, with_spaces=True)
        time.sleep(0.3)
        send_keys("^a^c")
        time.sleep(1.6)
        send_keys("^a{DEL}")
        check("target cleared before paste", target_text(tgt) == "")

        # first Enter only hands focus back
        tgt.set_focus()
        time.sleep(0.3)
        send_keys(args.hotkey)
        time.sleep(1.5)
        win = panel(pid)
        check("panel opens on hotkey", win is not None)
        if win is None:
            return 1

        check("typing filters the list", type_query(win, token))
        send_keys("{ENTER}")
        time.sleep(0.8)
        check("first Enter does not paste", target_text(tgt) == "", repr(target_text(tgt)))
        check("panel stays open after first Enter", panel_visible(pid))

        # second Enter pastes and hides
        send_keys("{ENTER}")
        time.sleep(1.3)
        check("second Enter pastes", target_text(tgt) == token, repr(target_text(tgt)))
        check("panel hides after paste", not panel_visible(pid))
        check("item stays on the clipboard", (GetData() or "").strip() == token)

        # destination gone -> explicit failure
        tgt = target(target_pid)
        tgt.set_focus()
        time.sleep(0.3)
        send_keys(args.hotkey)
        time.sleep(1.5)
        win = panel(pid)
        type_query(win, token)
        subprocess.run(["taskkill", "/PID", str(target_pid), "/F"], capture_output=True)
        time.sleep(1.2)

        win = panel(pid)
        for c in win.descendants(control_type="ListItem"):
            if token in c.window_text():
                c.click_input()
                break
        time.sleep(0.4)
        send_keys("{ENTER}")
        time.sleep(0.8)
        send_keys("{ENTER}")
        time.sleep(1.4)

        check("failed paste keeps the panel visible", panel_visible(pid))
        check("failed paste keeps the item on the clipboard", (GetData() or "").strip() == token)
        texts = "\n".join(
            c.window_text()
            for c in panel(pid).descendants(control_type="Text")
            if c.window_text()
        )
        check("failure surfaces an error message", "粘贴失败" in texts, repr(texts[-120:]))
        send_keys("{ESC}")
    finally:
        subprocess.run(["taskkill", "/PID", str(target_pid), "/F"], capture_output=True)

    failed = [r for r in results if not r[1]]
    print(f"\n=== {len(results) - len(failed)}/{len(results)} checks passed ===")
    for name, _, detail in failed:
        print(f"FAILED: {name} {detail}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
