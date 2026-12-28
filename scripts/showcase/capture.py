#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Takes the app captures of docs/images/app/ on an emulator, in light and dark.

Start an emulator with nothing to lose (`emulator -avd NAME -read-only`), install the build that is
about to ship and run `python3 scripts/showcase/capture.py [--fonts PATH] [screen ...]`. The screen
becomes 390 x 844 dp at 3x and the status bar shows only the time, in Fluvent, and a full battery.
The typeface comes from a checkout of https://github.com/LubrieDev/Fluvent, next to this one."""
import argparse
import hashlib
import html
import io
import os
import re
import subprocess
import sys
import time
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs" / "images" / "app"
APP = "org.axioma.calculator"
# With more than one emulator open, ANDROID_SERIAL names the one to use.
ADB = ["adb"] if os.environ.get("ANDROID_SERIAL") else ["adb", "-e"]


def adb(*words, data=False):
    done = subprocess.run([*ADB, *words], capture_output=True, stdin=subprocess.DEVNULL, timeout=60)
    return done.stdout if data else done.stdout.decode(errors="replace")


def shell(command):
    return adb("shell", command)


def nodes():
    shell("uiautomator dump /sdcard/window.xml")
    page = adb("exec-out", "cat", "/sdcard/window.xml", data=True).decode()
    for node in re.findall(r"<node [^>]*>", page):
        values = dict(re.findall(r'([\w-]+)="([^"]*)"', node))
        yield {html.unescape(values.get("text", "")), html.unescape(values.get("content-desc", ""))}, values


def bounds(name):
    for _ in range(4):  # The screen cannot be read while something moves on it.
        for names, values in nodes():
            if name in names:
                return list(map(int, re.findall(r"\d+", values["bounds"])))
        time.sleep(1)
    raise SystemExit(f"{name!r} is not on the screen")


def tap(name):
    left, top, right, bottom = bounds(name)
    shell(f"input tap {(left + right) // 2} {(top + bottom) // 2}")
    time.sleep(0.8)


def slide(letter, value):
    """Moves the slider of a letter to a value between -10 and 10."""
    left, top, right, bottom = bounds(f"Value of {letter}")
    thumb = 20 * 3
    x = left + thumb / 2 + (right - left - thumb) * (value + 10) / 20
    shell(f"input tap {round(x)} {(top + bottom) // 2}")
    time.sleep(0.8)


def write(text):
    """Types into the source editor and closes it."""
    time.sleep(1.2)  # Keys sent before it has the focus are lost.
    shell("input text " + "'" + text.replace(" ", "%s").replace("'", "'\\''") + "'")
    shell("input keyevent KEYCODE_ENTER")
    time.sleep(1)


def start(expression):
    shell(f"am force-stop {APP}")
    shell(f"am start -W -n {APP}/.MainActivity")
    time.sleep(3)
    tap("More options")
    tap("Edit expression")
    write(expression)


def menu(name):
    tap("More options")
    tap(name)
    time.sleep(3)


def result(expression):
    def screen():
        start(expression)
        tap("Calculate")
        time.sleep(1.5)
    return screen


def steps(expression):
    def screen():
        result(expression)()
        menu("Step by step")
        time.sleep(6)  # Every step is typeset on its own.
    return screen


def graph(*curves, **letters):
    def screen():
        start(curves[0])
        menu("Graph")
        for curve in curves[1:]:
            tap("Add curve")
            write(curve)
        for letter, value in letters.items():
            slide(letter, value)
        tap("Graph")  # The title: a touch takes the focus ring off the back button.
        time.sleep(5)
    return screen


SCREENS = {
    "solutions": result("abs(x-a)=x"),
    "integral": result("int(x^2*e^x)"),
    "matrix": result(r"\begin{bmatrix} 2 & 1 \\ 1 & 3 \end{bmatrix}^{-1}"),
    "ode": result("y'=y-y^3;y(0)=1/2"),
    "steps": steps("int(x*cos(x))"),
    "graph": graph("x^2+y^2=25", "y=x^2-4", "y=x/2+1"),
    "sliders": graph("y=a*sin(b*x)+c", a=4, b=2),
}


def dress(fonts):
    """Gives the system Fluvent as its typeface, so that the clock has it too. It lasts until the
    emulator restarts."""
    font = fonts / "variable" / "FluventSansSerif[wght].ttf"
    if not font.is_file():
        raise SystemExit(f"{font} is missing: clone https://github.com/LubrieDev/Fluvent or pass --fonts")
    system = "/system/fonts/Roboto-Regular.ttf"
    ours = hashlib.md5(font.read_bytes()).hexdigest()
    if ours in shell(f"md5sum {system}"):
        return
    adb("root")
    adb("wait-for-device")
    adb("push", str(font), "/data/local/tmp/clock.ttf")
    shell("setprop sys.boot_completed 0; umount " + system)
    shell(f"cd /data/local/tmp; chmod 644 clock.ttf; chcon u:object_r:system_file:s0 clock.ttf; mount --bind clock.ttf {system}")
    if ours not in shell(f"md5sum {system}"):
        raise SystemExit("The system typeface cannot be changed: use an emulator image without Google Play")
    shell("stop; start")
    for _ in range(60):
        time.sleep(1)
        if shell("getprop sys.boot_completed").strip() == "1":
            break
    time.sleep(8)  # The home screen is still being drawn.


def shoot(name, theme):
    data = adb("exec-out", "screencap", "-p", data=True)
    image = Image.open(io.BytesIO(data)).convert("RGB")
    image.save(OUT / f"{name}-{theme}.png", optimize=True)


def main():
    options = argparse.ArgumentParser(description=__doc__)
    options.add_argument("--fonts", type=Path, default=ROOT.parent / "Fluvent" / "fonts")
    options.add_argument("screens", nargs="*")
    options = options.parse_args()
    wanted = options.screens or list(SCREENS)
    if unknown := set(wanted) - set(SCREENS):
        raise SystemExit(f"Unknown: {', '.join(unknown)}. Screens: {', '.join(SCREENS)}")
    OUT.mkdir(parents=True, exist_ok=True)
    dress(options.fonts)
    shell("wm size 1170x2532; wm density 480; cmd overlay enable com.android.internal.systemui.navbar.gestural")
    shell("settings put system time_12_24 24")
    for key in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale", "sysui_demo_allowed"):
        shell(f"settings put global {key} {int(key == 'sysui_demo_allowed')}")
    for name in wanted:
        for theme in ("light", "dark"):
            shell(f"cmd uimode night {'yes' if theme == 'dark' else 'no'}")
            for change in ("exit", "enter", "clock -e hhmm 2033", "battery -e level 100 -e plugged false",
                           "network -e wifi show -e level 4 -e fully true", "network -e mobile hide",
                           "notifications -e visible false"):
                shell(f"am broadcast -a com.android.systemui.demo -e command {change}")
            SCREENS[name]()
            shoot(name, theme)
            print(name, theme, flush=True)


if __name__ == "__main__":
    main()
