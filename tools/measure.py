"""Private memory of UDM.exe: window open, closed to the tray, open again."""
import ctypes, ctypes.wintypes as w, os, subprocess, sys, time
u, k, p = ctypes.WinDLL("user32"), ctypes.WinDLL("kernel32"), ctypes.WinDLL("psapi")
k.OpenProcess.restype = w.HANDLE
class Mem(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [(n, ctypes.c_size_t) for n in
        ("peak_ws", "ws", "a", "b", "c", "d", "pagefile", "peak_pagefile", "private")]
def private(pid):
    h = k.OpenProcess(0x1010, False, pid); m = Mem(cb=ctypes.sizeof(Mem))
    p.GetProcessMemoryInfo(w.HANDLE(h), ctypes.byref(m), m.cb); k.CloseHandle(w.HANDLE(h))
    return m.private / 2**20
def windows(pid):
    out = []
    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(h, _):
        c = ctypes.create_unicode_buffer(64); u.GetClassNameW(h, c, 64); q = w.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(q))
        if q.value == pid and c.value in ("UDM.Window", "Window Class"): out.append((h, bool(u.IsWindowVisible(h)), bool(u.IsZoomed(h))))
        return True
    u.EnumWindows(each, 0); return out
def until(f, s=30):
    t = time.time()
    while time.time() - t < s:
        if f(): return time.time() - t
        time.sleep(.005)
    return float("nan")
exe = sys.argv[1]
for mode in sys.argv[2:]:
    env = dict(os.environ, UDM_TRIAL=mode, RUST_BACKTRACE="1")
    if mode != "cpu": env["SLINT_WGPU_CPU"] = "1"
    a = subprocess.Popen([exe, "--minimized"], env=env); time.sleep(6)
    row = [f"tray at first {private(a.pid):.0f}"]
    shown = lambda: any(v for _, v, _ in windows(a.pid))
    for turn in (1, 2, 3):
        t = time.time(); subprocess.Popen([exe], env=env); until(shown); row.append(f"shown in {time.time()-t:.2f} s")
        time.sleep(5); row.append(f"open {private(a.pid):.0f}")
        if turn == 2: [u.ShowWindow(h, 3) for h, v, _ in windows(a.pid) if v]; time.sleep(1)
        if turn == 3: row.append(f"maximized again {any(z for _, v, z in windows(a.pid) if v)}")
        [u.PostMessageW(h, 0x10, 0, 0) for h, v, _ in windows(a.pid) if v]
        time.sleep(3); row.append(f"closed {private(a.pid):.0f}, windows {len(windows(a.pid))}")
    print(mode, "|", " | ".join(row), "| alive", a.poll() is None, flush=True)
    a.kill(); a.wait(); time.sleep(1)
