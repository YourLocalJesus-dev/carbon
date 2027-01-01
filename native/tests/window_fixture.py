"""Target a Carbon test window without sending input to the foreground application."""
from ctypes import WINFUNCTYPE, byref, c_int, c_ulong, c_void_p, create_unicode_buffer, windll
from ctypes.wintypes import RECT
import time

user = windll.user32
user.SetProcessDPIAware()


def window(proc, expected):
    found = []

    @WINFUNCTYPE(c_int, c_void_p, c_void_p)
    def check(handle, _):
        pid = c_ulong()
        user.GetWindowThreadProcessId(handle, byref(pid))
        if pid.value == proc.pid and user.IsWindowVisible(handle):
            title = create_unicode_buffer(512)
            user.GetWindowTextW(handle, title, len(title))
            if expected in title.value:
                found.append(handle)
        return 1

    for _ in range(150):
        assert proc.poll() is None, proc.returncode
        user.EnumWindows(check, 0)
        if found:
            print("PASS", expected, flush=True)
            time.sleep(.6)
            return found[0]
        time.sleep(.2)
    raise AssertionError(f"Window missing for {expected}")


def click_row(handle, index):
    # Post only to the test window. Horizontal tabs, bookmarks bar hidden.
    rect = RECT()
    assert user.GetClientRect(handle, byref(rect))
    y = round((76 + 130 + 32 + index * 64) * user.GetDpiForWindow(handle) / 96)
    assert y < rect.bottom
    click(handle, rect.right // 2, y)


def click(handle, x, y):
    point = (y << 16) | x
    for message, buttons in [(0x200, 0), (0x201, 1), (0x202, 0)]:
        assert user.PostMessageW(handle, message, buttons, point)
        time.sleep(.16)
    time.sleep(.6)


def select_tab(handle, number, count):
    """Select a visible horizontal tab by one-based index in the default layout."""
    rect = RECT()
    assert user.GetClientRect(handle, byref(rect))
    scale = user.GetDpiForWindow(handle) / 96
    width = min(220, (rect.right / scale - 56) / count)
    assert width >= 44, "Test window is too narrow to show every tab"
    click(handle, round((8 + (number - .5) * width) * scale), round(18 * scale))


def wait_for(condition):
    for _ in range(60):
        if condition():
            return
        time.sleep(.25)
    raise AssertionError("Task manager failed to update")


def rows(control):
    lines = []
    for i in range(user.SendMessageW(control, 0x18B, 0, 0)):  # LB_GETCOUNT
        length = user.SendMessageW(control, 0x18A, i, 0)
        text = create_unicode_buffer(max(1024, length + 1))
        user.SendMessageW(control, 0x189, i, text)
        lines.append(text.value)
    return lines
