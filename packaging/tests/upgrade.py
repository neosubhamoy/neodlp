#!/usr/bin/env python3
"""Installs NeoDLP 0.4.5, upgrades it with a new package and checks the result.

    upgrade.py <nsis|msi|app|deb|rpm> <hand|updater|bridge> <folder with packages> [package_check]

`hand` starts the new package like a user does, `updater` lets the app's own updater do it. That
needs the output of `cargo xtask release <folder> v1.0.0 http://127.0.0.1:8765` in the folder and
`package_check` (crates/core/examples), which also tries mpv's library. The packages must have
version 1.0.0: `cargo xtask bundle host 1.0.0`.

`bridge` lets 0.4.6 update itself with Tauri's updater, which is how users get to 1.0.0. It has to
be in `old` in the folder, and to press its own buttons (`update-by-itself.js`).

This installs and removes programs and writes to the app's data, so it only runs on machines that
are thrown away afterwards.
"""

import http.server
import json
import os
import platform
import re
import shutil
import sqlite3
import struct
import subprocess
import sys
import tarfile
import threading
import time
import urllib.request
from contextlib import closing
from pathlib import Path

ID = "com.neosubhamoy.neodlp"
OLD, BRIDGE, NEW = "0.4.5", "0.4.6", "1.0.0"
PORT = 8765
SYSTEM = platform.system()
ARM = platform.machine().lower() in ("arm64", "aarch64")
HOME = Path.home()
# GitHub's machines set these to the folders of another user than the one these tests run as.
for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
    os.environ.pop(name, None)
TEMP = Path(os.environ.get("RUNNER_TEMP", "/tmp")) / "neodlp-upgrade"
CONFIG = {
    "Windows": Path(os.environ.get("APPDATA", "")),
    "Darwin": HOME / "Library/Application Support",
    "Linux": HOME / ".config",
}[SYSTEM] / ID
DATABASE = CONFIG / "database.db"

# How the package is named, how it was in 0.4.5 and what the bundler writes into the program.
KINDS = {
    "nsis": (f"NeoDLP_*_{'arm64' if ARM else 'x64'}-setup.exe", b"NSS"),
    "msi": (f"NeoDLP_*_{'arm64' if ARM else 'x64'}_en-US.msi", b"MSI"),
    "app": (f"NeoDLP_{'aarch64' if ARM else 'x64'}.app.tar.gz", b"UNK"),
    "deb": (f"NeoDLP_*_{'arm64' if ARM else 'amd64'}.deb", b"DEB"),
    "rpm": (f"NeoDLP-*-1.{'aarch64' if ARM else 'x86_64'}.rpm", b"RPM"),
}


class Failed(Exception):
    pass


def expect(condition, problem):
    if not condition:
        raise Failed(problem)


def step(text):
    print(f"== {text}", flush=True)


def run(*command, **options):
    print("$", *command, flush=True)
    return subprocess.run([str(part) for part in command], check=True, timeout=900, **options)


def download(url, path):
    for attempt in range(3):
        try:
            with urllib.request.urlopen(url, timeout=30) as response, open(path, "wb") as file:
                shutil.copyfileobj(response, file)
            return
        except OSError as error:
            print(f"{url}: {error}", flush=True)
    raise Failed(f"Could not download {url}")


def wait_for(condition, seconds, problem):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := condition():
            return result
        time.sleep(1)
    raise Failed(problem)


# Installed programs

def windows_entries():
    """What the list of installed apps has for NeoDLP: version, folder, uninstaller and key."""
    import winreg
    path = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
    found = {}
    for hive in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
        for view in (winreg.KEY_WOW64_64KEY, winreg.KEY_WOW64_32KEY):
            try:
                root = winreg.OpenKey(hive, path, 0, winreg.KEY_READ | view)
            except OSError:
                continue
            for index in range(winreg.QueryInfoKey(root)[0]):
                name = winreg.EnumKey(root, index)
                with winreg.OpenKey(root, name) as key:
                    def value(of):
                        try:
                            return winreg.QueryValueEx(key, of)[0]
                        except OSError:
                            return ""
                    if value("DisplayName") == "NeoDLP":
                        # The user's part of the registry looks the same in both views.
                        entry = (value("DisplayVersion"), value("InstallLocation").strip('"'), value("UninstallString"), name)
                        found[(hive, *entry)] = entry
    return list(found.values())


def registry(kind, path, name=""):
    import winreg
    hive = winreg.HKEY_CURRENT_USER if kind == "nsis" else winreg.HKEY_LOCAL_MACHINE
    with winreg.OpenKey(hive, path) as key:
        return winreg.QueryValueEx(key, name)[0]


def installed_versions(kind):
    if SYSTEM == "Windows":
        return [entry[0] for entry in windows_entries()]
    if kind == "app":
        plist = Path("/Applications/NeoDLP.app/Contents/Info.plist")
        if not plist.exists():
            return []
        read = run("plutil", "-extract", "CFBundleShortVersionString", "raw", plist, capture_output=True, text=True)
        return [read.stdout.strip()]
    query = {
        "deb": ["dpkg-query", "-W", "-f", "${Version} ${Status}\n", "neo-dlp", "neodlp"],
        "rpm": ["rpm", "-qa", "--qf", "%{VERSION} installed\n", "NeoDLP", "neodlp", "neo-dlp"],
    }[kind]
    lines = subprocess.run(query, capture_output=True, text=True).stdout.splitlines()
    return [line.split()[0] for line in lines if line.endswith("installed")]


def spare_the_runner():
    """Windows Installer ends the programs that have our files open. On GitHub's machines that can be
    the one that runs this job (`provjobd.exe`), and then the job hangs without a log."""
    import winreg
    policies = r"SOFTWARE\Policies\Microsoft\Windows\Installer"
    with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, policies, 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
        winreg.SetValueEx(key, "DisableAutomaticApplicationShutdown", 0, winreg.REG_DWORD, 1)


def msiexec(*arguments):
    command = ["msiexec", *map(str, arguments), "/qn", "/norestart"]
    print("$", *command, flush=True)
    code = subprocess.run(command, timeout=600).returncode
    # 3010: done, but wants a restart, for example to delete a file that was open.
    expect(code in (0, 3010), f"msiexec ended with {code}")


def install(kind, package):
    step(f"Install {package.name}")
    if kind == "nsis":
        run(package, "/S")
    elif kind == "msi":
        msiexec("/i", package)
    elif kind == "app":
        shutil.rmtree("/Applications/NeoDLP.app", ignore_errors=True)
        with tarfile.open(package) as archive:
            archive.extractall("/Applications", filter="tar")
    elif kind == "deb":
        run("apt-get", "install", "-y", "--no-install-recommends", package)
    else:
        run("dnf", "install", "-y", "--setopt=install_weak_deps=False", "--nogpgcheck", package)


def program(kind):
    if SYSTEM == "Windows":
        command = registry(kind, r"Software\Microsoft\Windows\CurrentVersion\Run", "NeoDLP")
        expect(command.startswith('"') and re.search(r'neodlp\.exe" --hidden( --autostart)?$', command), f"Autostart runs {command}")
        return Path(command.split('"')[1])
    return Path("/Applications/NeoDLP.app/Contents/MacOS/neodlp" if kind == "app" else "/usr/bin/neodlp")


# The running app

def start(exe, log):
    return subprocess.Popen([str(exe)], stdout=open(log, "wb"), stderr=subprocess.STDOUT)


def stop_all():
    """Ends every copy of the app, also those an installer has started."""
    if SYSTEM == "Windows":
        subprocess.run(["taskkill", "/F", "/T", "/IM", "neodlp.exe"], capture_output=True)
    else:
        subprocess.run(["pkill", "-x", "neodlp"], capture_output=True)
    time.sleep(2)


def is_running():
    command = ["tasklist", "/FI", "IMAGENAME eq neodlp.exe"] if SYSTEM == "Windows" else ["pgrep", "-lx", "neodlp"]
    return "neodlp" in subprocess.run(command, capture_output=True, text=True).stdout


def open_database():
    return sqlite3.connect(DATABASE, timeout=20)


def tables():
    if not DATABASE.exists():
        return 0
    try:
        # A connection's own `with` doesn't close it, and Windows can't delete files that are open.
        with closing(open_database()) as database:
            return database.execute("SELECT count(*) FROM sqlite_master WHERE name = 'downloads'").fetchone()[0]
    except sqlite3.Error:
        return 0


SETTING = ("max_parallel_downloads", "4")


def add_data(exe):
    """Lets the old app create its data and adds a finished download and a setting."""
    step("Use the old version")
    app = start(exe, TEMP / "old.log")
    try:
        wait_for(tables, 90, "The old version didn't create its database")
        time.sleep(8)
    finally:
        app.kill()
        stop_all()
        print((TEMP / "old.log").read_text(errors="replace"))
    database = open_database()
    database.execute("INSERT INTO video_info (video_id, title, url, host) VALUES ('v1', 'Täst 视频', 'https://x.example/v1', 'x')")
    database.execute(
        "INSERT INTO downloads (download_id, download_status, video_id, format_id, filepath)"
        " VALUES ('d1', 'completed', 'v1', '18', '/tmp/v1.mp4')"
    )
    database.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)", SETTING)
    database.commit()
    database.close()


def check_data():
    database = open_database()
    downloads = database.execute(
        "SELECT download_status, filepath, title FROM downloads JOIN video_info USING (video_id) WHERE download_id = 'd1'"
    ).fetchall()
    expect(downloads == [("completed", "/tmp/v1.mp4", "Täst 视频")], f"The download has become {downloads}")
    values = database.execute("SELECT value FROM settings WHERE key = ?", SETTING[:1]).fetchall()
    expect(values == [SETTING[1:]], f"The setting has become {values}")
    database.close()


def ask_like_the_browser(kind):
    """Starts the messaging host from the manifest the browser would use and talks to the app."""
    if SYSTEM == "Windows":
        manifest = Path(registry(kind, rf"Software\Google\Chrome\NativeMessagingHosts\{ID}"))
    elif kind == "app":
        manifest = HOME / f"Library/Application Support/Google/Chrome/NativeMessagingHosts/{ID}.json"
    else:
        manifest = Path(f"/etc/opt/chrome/native-messaging-hosts/{ID}.json")
    wait_for(manifest.exists, 30, f"{manifest} is missing")
    host = manifest.parent / json.loads(manifest.read_text())["path"]
    message = json.dumps({"command": "download"}).encode()
    result = subprocess.run([str(host)], input=struct.pack("=I", len(message)) + message, capture_output=True, timeout=60)
    answers, rest = [], result.stdout
    while rest:
        size = struct.unpack("=I", rest[:4])[0]
        answers.append(json.loads(rest[4 : 4 + size]))
        rest = rest[4 + size :]
    if SYSTEM == "Windows" and (not answers or answers[-1].get("status") != "success"):
        # Windows sometimes refuses the port: is it reserved, or does another program have it?
        subprocess.run(["netsh", "interface", "ipv4", "show", "excludedportrange", "protocol=tcp"])
        subprocess.run("netstat -ano | findstr 53511", shell=True)
    expect(answers and answers[-1].get("status") == "success", f"The browser got {answers}, {result.stderr}")


def check_app(kind):
    exe = program(kind)
    step(f"Use {exe}")
    marker = b"__TAURI_BUNDLE_TYPE_VAR_"
    content = exe.read_bytes()
    found = [part[:3] for part in content.split(marker)[1:]]
    expect(found == [KINDS[kind][1]], f"The package type in the app is {found}")
    log = TEMP / "new.log"
    app = start(exe, log)
    try:
        time.sleep(12)
        expect(app.poll() is None, f"The app ended with {app.returncode}")
        ask_like_the_browser(kind)
        expect(app.poll() is None, f"The app ended with {app.returncode}")
    finally:
        app.kill()
        stop_all()
        print(log.read_text(errors="replace"))
    check_data()
    check_autostart(kind)


def check_autostart(kind):
    """The system's entry has to say who starts the app, which then ends if the user doesn't want that."""
    step("Start with the system, although that is turned off")
    if SYSTEM == "Windows":
        entry = registry(kind, r"Software\Microsoft\Windows\CurrentVersion\Run", "NeoDLP")
    elif kind == "app":
        entry = (HOME / f"Library/LaunchAgents/{ID}.plist").read_text()
    else:
        entry = Path("/etc/xdg/autostart/neodlp-autostart.desktop").read_text()
    expect("--hidden" in entry and "--autostart" in entry, f"The entry is {entry}")
    with closing(open_database()) as database:
        database.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('autostart', ?)", (json.dumps({"value": False}),))
        database.commit()
    app = subprocess.Popen([str(program(kind)), "--hidden", "--autostart"])
    try:
        code = app.wait(timeout=30)
        expect(code == 0, f"The app ended with {code}")
    except subprocess.TimeoutExpired:
        raise Failed("The app stays although autostart is turned off")
    finally:
        app.kill()
        stop_all()
    with closing(open_database()) as database:
        database.execute("DELETE FROM settings WHERE key = 'autostart'")
        database.commit()


def check_files(kind):
    """What a package manager doesn't tell by itself."""
    if kind == "app":
        contents = Path("/Applications/NeoDLP.app/Contents")
        names = ["Frameworks/libmpv.dylib", "Resources/licenses/README.txt", "Resources/yt-dlp-plugins", "Resources/neodlp-pot.js"]
        names += [f"MacOS/{name}" for name in ("yt-dlp", "ffmpeg", "ffprobe", "deno")]
    elif SYSTEM == "Windows":
        contents = program(kind).parent
        names = ["libmpv-2.dll", "vulkan-1.dll", "licenses/README.txt", "yt-dlp-plugins", "neodlp-pot.js", "neodlp-msghost.exe"]
        names += [f"{name}.exe" for name in ("yt-dlp", "ffmpeg", "ffprobe", "aria2c", "deno")]
    else:
        contents = Path("/")
        names = [f"usr/bin/{name}" for name in ("yt-dlp", "deno", "neodlp-msghost", "ffmpeg", "aria2c")]
        names += ["usr/lib/NeoDLP/yt-dlp-plugins", "usr/lib/NeoDLP/neodlp-pot.js", "etc/xdg/autostart/neodlp-autostart.desktop"]
        names += ["usr/share/applications/NeoDLP.desktop", "usr/share/icons/hicolor/128x128/apps/neodlp.png"]
        libraries = run("ldd", "/usr/bin/neodlp", capture_output=True, text=True).stdout
        expect("not found" not in libraries, libraries)
        expect("webkit" not in libraries and "gtk" not in libraries, libraries)
    missing = [name for name in names if not (contents / name).exists()]
    expect(not missing, f"Missing in {contents}: {missing}")
    folder = program(kind).parent
    # 0.4.5 had this program.
    old = folder / f"neodlp-pot{program(kind).suffix}"
    expect(not old.exists(), f"{old} was left behind")
    for name in ("yt-dlp", "ffmpeg", "ffprobe", "aria2c", "deno"):
        # On macOS it comes from Homebrew.
        if kind != "app" or name != "aria2c":
            run(folder / f"{name}{program(kind).suffix}", "-version" if name.startswith("ff") else "--version", stdout=subprocess.DEVNULL)


# The updater

def serve(folder):
    handler = lambda *arguments: http.server.SimpleHTTPRequestHandler(*arguments, directory=str(folder))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def beside(exe, tool):
    copy = exe.parent / tool.name
    shutil.copy2(tool, copy)
    return copy


def update_itself(kind, tool):
    step("Let the updater do it")
    check = beside(program(kind), tool)
    run(check, "update", kind, OLD)
    wait_for(lambda: installed_versions(kind) == [NEW], 180, f"Still {installed_versions(kind)}")
    if SYSTEM == "Windows":
        wait_for(is_running, 60, "The installer didn't start the app again")
        stop_all()


def update_bridge(kind):
    step("Let Tauri's updater do it")
    log = TEMP / "bridge.log"
    app = start(program(kind), log)
    try:
        wait_for(lambda: installed_versions(kind) == [NEW], 180, f"Still {installed_versions(kind)}")
        wait_for(lambda: app.poll() is not None, 60, "The old version didn't end")
        wait_for(is_running, 60, "The new version wasn't started")
    finally:
        stop_all()
        print(log.read_text(errors="replace"))


def play(kind, tool, folder):
    step("Play a video with mpv")
    # The app has worked without it until here.
    if kind == "deb":
        newest = subprocess.run(["apt-get", "install", "-y", "--no-install-recommends", "libmpv2"]).returncode == 0
        if not newest:
            run("apt-get", "install", "-y", "--no-install-recommends", "libmpv1")
    elif kind == "rpm":
        run("dnf", "install", "-y", "--setopt=install_weak_deps=False", "libmpv.so.2()(64bit)")
    exe = program(kind)
    ffmpeg = exe.parent / f"ffmpeg{exe.suffix}"
    clip = folder / "clip.mp4"
    source = ["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:duration=6"]
    run(ffmpeg, "-y", "-loglevel", "error", *source, "-pix_fmt", "yuv420p", "-movflags", "+faststart", clip)
    check = beside(exe, tool)
    try:
        run(check, "play", f"http://127.0.0.1:{PORT}/{clip.name}")
    finally:
        # The bundle's signature doesn't include it.
        check.unlink()


def merge(kind, tool, folder):
    """yt-dlp needs FFmpeg for this, and completes a download without merging it if FFmpeg is missing."""
    step("Merge a video and its sound")
    exe = program(kind)
    video = ["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:duration=4"]
    sound = ["-f", "lavfi", "-i", "sine=duration=4", "-c:a", "aac"]
    (folder / "dash").mkdir(exist_ok=True)
    clip = folder / "dash/merge.mpd"
    # On Windows FFmpeg only finds the folder for the clip's pieces if it is the current one.
    run(exe.parent / f"ffmpeg{exe.suffix}", "-y", "-loglevel", "error", *video, *sound, "-pix_fmt", "yuv420p", "-f", "dash", clip.name, cwd=clip.parent)
    url = f"http://127.0.0.1:{PORT}/dash/{clip.name}"

    def check(exe):
        copy = beside(exe, tool)
        try:
            run(copy, "merge", url)
        finally:
            copy.unlink()

    check(exe)
    if kind == "app":
        # On a Mac the app may be started from any folder.
        app = Path("/Applications/NeoDLP.app")
        moved = TEMP / "Other Folder/NeoDLP.app"
        moved.parent.mkdir(exist_ok=True)
        shutil.move(app, moved)
        try:
            check(moved / "Contents/MacOS/neodlp")
        finally:
            shutil.move(moved, app)


def token(kind, tool):
    step("Make a PO token")
    check = beside(program(kind), tool)
    try:
        run(check, "token")
    finally:
        check.unlink()


def uninstall(kind):
    step("Uninstall")
    if kind == "nsis":
        run(windows_entries()[0][2].strip('"'), "/S")
    elif kind == "msi":
        msiexec("/x", windows_entries()[0][3])
    elif kind == "app":
        shutil.rmtree("/Applications/NeoDLP.app")
    else:
        run(*({"deb": ["apt-get", "remove", "-y", "neo-dlp"], "rpm": ["dnf", "remove", "-y", "neo-dlp"]}[kind]))
    # The NSIS uninstaller goes on in a copy of itself.
    wait_for(lambda: not installed_versions(kind), 60, "It is still installed")
    # Windows may keep a file open for a moment, and the next test wants to start without data.
    wait_for(lambda: shutil.rmtree(CONFIG, ignore_errors=True) or not CONFIG.exists(), 60, f"Could not delete {CONFIG}")


def main(kind, way, folder, tool=None):
    expect(os.environ.get("GITHUB_ACTIONS") or os.environ.get("DISPOSABLE_MACHINE"), "Only for machines that are thrown away")
    folder = Path(folder).resolve()
    tool = tool and Path(tool).resolve()
    TEMP.mkdir(parents=True, exist_ok=True)
    expect(not installed_versions(kind), "NeoDLP is installed already")
    expect(not CONFIG.exists(), f"There is data in {CONFIG} already")
    pattern = KINDS[kind][0]
    new = list(folder.glob(pattern.replace("*", NEW, 1)))
    expect(len(new) == 1, f"Expected one package {pattern}, found {new}")
    before = BRIDGE if way == "bridge" else OLD
    old = TEMP / pattern.replace("*", before)
    # On macOS the new one has the same name.
    if way == "bridge":
        shutil.copy(folder / "old" / old.name, old)
    elif "*" in pattern and (folder / old.name).exists():
        shutil.copy(folder / old.name, old)
    else:
        download(f"https://github.com/neosubhamoy/neodlp/releases/download/v{OLD}/{old.name}", old)

    # 0.4.6 would update itself before it has any data.
    if way != "bridge":
        serve(folder)
    if kind == "msi":
        spare_the_runner()
    install(kind, old)
    expect(installed_versions(kind) == [before], f"Installed: {installed_versions(kind)}")
    add_data(program(kind))
    if way == "updater":
        update_itself(kind, tool)
    elif way == "bridge":
        serve(folder)
        update_bridge(kind)
    else:
        install(kind, new[0])
    expect(installed_versions(kind) == [NEW], f"Installed: {installed_versions(kind)}")
    check_files(kind)
    check_app(kind)
    if tool:
        play(kind, tool, folder)
        merge(kind, tool, folder)
        token(kind, tool)
    uninstall(kind)
    print(f"Upgrading with {kind} works ({way})")


if __name__ == "__main__":
    if len(sys.argv) not in (4, 5) or sys.argv[1] not in KINDS or sys.argv[2] not in ("hand", "updater", "bridge"):
        sys.exit(__doc__)
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        main(*sys.argv[1:])
    except (Failed, OSError, subprocess.SubprocessError) as error:
        print(f"::error title=Upgrade test ({sys.argv[1]}, {sys.argv[2]})::{error}")
        sys.exit(1)
