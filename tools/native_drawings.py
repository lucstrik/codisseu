#!/usr/bin/env python3
"""Exercise the native drawing panel, canvas and project restoration.

Run through private_native_run.py. Each run owns HOME, projects, profile and
executable. AT-SPI locates controls and fills the named-drawing field on a
private D-Bus session. XTest clicks and shortcuts target the verified process.
No personal data, clipboard injection or language provider is used.
"""
import argparse
import ctypes as C
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

from PIL import ImageGrab

from native_controls import X11


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--scale', type=float, choices=[1., 1.25], default=1.)
    args = parser.parse_args()
    assert Path(os.environ['XAUTHORITY']).parent.name.startswith('storm-private-'), 'Use private_native_run.py'
    if os.environ.get('CODISSEU_DRAWINGS_PRIVATE_BUS') != '1':
        access = Path.home() / '.local/share/storm-tools/editor-native-access-20261022/root/usr/lib/x86_64-linux-gnu'
        with tempfile.TemporaryDirectory(prefix='codisseu-native-drawings-bus-') as bus_home:
            home = Path(bus_home)
            env = dict(os.environ, CODISSEU_DRAWINGS_PRIVATE_BUS='1', HOME=bus_home,
                       XDG_CONFIG_HOME=str(home / 'config'), XDG_DATA_HOME=str(home / 'data'),
                       XDG_CACHE_HOME=str(home / 'cache'), XDG_STATE_HOME=str(home / 'state'))
            env.pop('AT_SPI_BUS_ADDRESS', None)
            if (access / 'girepository-1.0/Atspi-2.0.typelib').is_file():
                env.update(GI_TYPELIB_PATH=str(access / 'girepository-1.0'), LD_LIBRARY_PATH=str(access))
            return subprocess.call(['dbus-run-session', '--', sys.executable,
                                    str(Path(__file__).resolve()), *sys.argv[1:]], env=env)

    import dbus
    import gi
    gi.require_version('Atspi', '2.0')
    from gi.repository import Atspi, GLib

    bus = dbus.SessionBus()
    status = dbus.Interface(bus.get_object('org.a11y.Bus', '/org/a11y/bus'),
                            'org.freedesktop.DBus.Properties')
    status.Set('org.a11y.Status', 'IsEnabled', dbus.Boolean(True))
    status.Set('org.a11y.Status', 'ScreenReaderEnabled', dbus.Boolean(True))
    Atspi.init()
    Atspi.get_desktop(0)
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    source_binary = args.binary.resolve()
    digest = hashlib.sha256(source_binary.read_bytes()).hexdigest()
    base = Path(tempfile.mkdtemp(prefix='codisseu-native-drawings-'))
    base.chmod(0o700)
    robot = X11()
    app = None
    report = {
        'scenario': 'native Excalidraw panel, canvas and project A/B/A restoration',
        'success': False, 'scale': args.scale, 'source_binary': str(source_binary),
        'binary_sha256': digest, 'checks': [], 'runs': [], 'captures': [],
        'transport': 'authenticated private X11 and D-Bus; AT-SPI, XTest and WM_DELETE; owned PID verified',
        'limits': ['Linux X11/software Vulkan; no Wayland, Windows or macOS',
                   'Gesture adapter uses fixed logical canvas coordinates at 1280x800',
                   'Does not execute project applications, start providers or contact network services'],
    }

    def wait(predicate, seconds=20, *, condition='native drawing state'):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            value = predicate()
            if value:
                return value
            assert app is not None and app.poll() is None, f'application exited: {None if app is None else app.returncode}'
            time.sleep(.03)
        raise TimeoutError(f'Timed out waiting for {condition}')

    def scaled(value):
        return round(value * args.scale)

    def controls(label, *, panel=False, row=False, selected=False, role=None):
        pending = []
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            try:
                child = desktop.get_child_at_index(i)
                if child and child.get_process_id() == app.pid:
                    pending.append(child)
            except GLib.GError:
                continue
        x, y, _, _ = robot.geometry()
        while pending:
            node = pending.pop()
            if node is None:
                continue
            try:
                pending.extend(node.get_child_at_index(i) for i in range(node.get_child_count()))
                if role and node.get_role_name() != role:
                    continue
                name = ' '.join((node.get_name() or '').split())
                if row:
                    if not name.startswith('Abrir desenho '):
                        continue
                    path = name.removeprefix('Abrir desenho ')
                    if path != label and not path.endswith('/' + label):
                        continue
                elif label is not None and name != label:
                    continue
                if selected:
                    states = node.get_state_set()
                    if not (states.contains(Atspi.StateType.PRESSED) or
                            states.contains(Atspi.StateType.CHECKED)):
                        continue
                bounds = node.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
                if bounds.width <= 0 or bounds.height <= 0:
                    continue
                if panel and not (scaled(40) <= bounds.x - x < scaled(340)):
                    continue
                point = bounds.x - x + bounds.width // 2, bounds.y - y + bounds.height // 2
                yield node, point
            except (AttributeError, GLib.GError):
                continue

    def find(label, *, panel=False, row=False, selected=False, role=None):
        return next(controls(label, panel=panel, row=row, selected=selected, role=role), None)

    def click(label=None, *, panel=False, row=False, role=None):
        _, point = wait(lambda: find(label, panel=panel, row=row, role=role),
                        condition=repr(label or role))
        robot.click(*point)

    def fill(label, text):
        node, _ = wait(lambda: find(label), condition=repr(label))
        assert node.get_editable_text_iface().set_text_contents(text)
        wait(lambda: Atspi.Text.get_text(node, 0, -1) == text, condition=f'text entered in {label}')

    def open_drawings_panel():
        click('Desenhos · Excalidraw')
        wait(lambda: find('Desenhos', panel=True), condition='Desenhos panel')

    def wait_for_row(path):
        return wait(lambda: find(path.name, panel=True, row=True), condition=f'drawing row for {path.name}')

    def capture(name):
        assert robot.pid(robot.window) == app.pid
        x, y, width, height = robot.geometry()
        robot.t.XTestFakeMotionEvent(robot.display, -1, x + width - 2, y + height - 2, 0)
        robot.x.XFlush(robot.display)
        # Settling is for the screenshot. State assertions use AT-SPI and disk.
        time.sleep(.15)
        path = out / (name + '.png')
        ImageGrab.grab(xdisplay=os.environ['DISPLAY']).crop((x, y, x + width, y + height)).save(path)
        report['captures'].append({'path': path.name, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
                                   'size_px': [width, height], 'source': 'real X11 window pixels'})

    def close_window(name):
        nonlocal app

        class Message(C.Structure):
            _fields_ = [('type', C.c_int), ('serial', C.c_ulong), ('send_event', C.c_int),
                        ('display', C.c_void_p), ('window', C.c_ulong), ('message_type', C.c_ulong),
                        ('format', C.c_int), ('data', C.c_long * 5)]

        class Event(C.Union):
            _fields_ = [('message', Message), ('pad', C.c_long * 24)]

        assert robot.pid(robot.window) == app.pid
        event = Event()
        event.message = Message(33, 0, 1, robot.display, robot.window,
                                robot.x.XInternAtom(robot.display, b'WM_PROTOCOLS', 0), 32,
                                (C.c_long * 5)(robot.x.XInternAtom(robot.display, b'WM_DELETE_WINDOW', 0), 0, 0, 0, 0))
        robot.x.XSendEvent.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_long, C.POINTER(Event)]
        robot.x.XSendEvent(robot.display, robot.window, 0, 0, C.byref(event))
        robot.x.XFlush(robot.display)
        app.wait(timeout=20)
        assert app.returncode == 0, f'{name}: exit {app.returncode}'
        report['runs'][-1]['exit_code'] = app.returncode
        report['checks'].append(name + ': clean WM_DELETE and session persistence')
        app = None

    def visible_count(scene_path):
        try:
            scene = json.loads(scene_path.read_text())
            return len([element for element in scene['elements'] if not element.get('isDeleted', False)])
        except (OSError, ValueError, KeyError):
            return None

    try:
        binary = base / 'codisseu-under-test'
        # Freeze the complete corpus against concurrent Cargo rebuilds.
        shutil.copy2(source_binary, binary)
        home = base / 'home'
        a, b = base / 'Project A', base / 'Project B'
        for directory in [home, a, b]:
            directory.mkdir()
        drawing = a / 'architecture.excalidraw'
        discovered = a / 'docs/overview.excalidraw.json'
        discovered.parent.mkdir()
        seed = {'type': 'excalidraw', 'version': 2, 'source': 'codisseu-native-fixture',
                'elements': [], 'appState': {'viewBackgroundColor': '#ffffff'}, 'files': {},
                'nativeFixture': {'preserve': 'owned synthetic field'}}
        drawing.write_text(json.dumps(seed) + '\n')
        discovered.write_bytes(drawing.read_bytes())
        profile = home / 'state/profile.json'
        env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home / 'config'),
                   XDG_DATA_HOME=str(home / 'data'), XDG_CACHE_HOME=str(home / 'cache'),
                   XDG_STATE_HOME=str(home / 'state'), WINIT_UNIX_BACKEND='x11',
                   WINIT_X11_SCALE_FACTOR=str(args.scale), LANG='C.UTF-8')
        for key in ['CODISSEU_RESOURCE_DIR', 'CODISSEU_PROVIDER_CONFIG', 'AT_SPI_BUS_ADDRESS']:
            env.pop(key, None)

        def launch(name, project, open_file=None):
            nonlocal app
            session = home / ('state/' + name + '.json')
            ready = out / (name + '-ready.png')
            command = [str(binary), '--no-restore', '--no-auto-providers', '--workspace', str(project),
                       '--session', str(session), '--profile', str(profile), '--capture', str(ready)]
            if open_file is not None:
                command.extend(['--open', str(open_file)])
            with (out / (name + '.log')).open('w') as log:
                cwd = project.parent if project.is_file() else project
                app = subprocess.Popen(command, cwd=cwd, env=env, stdout=log,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            report['runs'].append({'name': name, 'pid': app.pid, 'command': command, 'exit_code': None})
            wait(lambda: ready.with_suffix('.json').is_file(), 90)
            state = json.loads(ready.with_suffix('.json').read_text())
            observed = state['observed']
            assert state['pixels_per_point'] == args.scale, state['pixels_per_point']
            assert observed['providers'] == [], observed['providers']
            assert not observed['provider_startup']['needs_trust'], observed['provider_startup']
            assert observed['provider_startup']['error'] is None, observed['provider_startup']
            paths = [document['path'] for document in observed['documents']]
            report['runs'][-1]['observed_document_paths'] = paths
            identity = observed['workspace_file'] or observed['workspace']
            assert identity == str(project), identity
            wait(lambda: robot.find(app.pid, (scaled(1280), scaled(800))))
            assert hashlib.sha256(Path(f'/proc/{app.pid}/exe').read_bytes()).hexdigest() == digest
            robot.focus()
            return session, paths

        session, paths = launch('draw-and-save', a, drawing)
        assert paths == [str(drawing)], paths
        robot.click(scaled(850), scaled(550))
        robot.key('r')
        wait(lambda: find('Retângulo · R ou 3', selected=True), condition='active rectangle tool')
        x, y, width, height = robot.geometry()
        assert robot.pid(robot.window) == app.pid and robot.focused()
        start, end = (650, 330), (850, 450)
        for point in [start, end]:
            assert 0 <= scaled(point[0]) < width and 0 <= scaled(point[1]) < height
        robot.t.XTestFakeMotionEvent(robot.display, -1, x + scaled(start[0]), y + scaled(start[1]), 0)
        robot.x.XFlush(robot.display)
        time.sleep(.2)
        robot.t.XTestFakeButtonEvent(robot.display, 1, 1, 0)
        robot.x.XFlush(robot.display)
        time.sleep(.25)
        for step in range(1, 13):
            px = start[0] + (end[0] - start[0]) * step / 12
            py = start[1] + (end[1] - start[1]) * step / 12
            robot.t.XTestFakeMotionEvent(robot.display, -1, x + scaled(px), y + scaled(py), 0)
            robot.x.XFlush(robot.display)
            time.sleep(.04)
        time.sleep(.2)
        robot.t.XTestFakeButtonEvent(robot.display, 1, 0, 0)
        robot.x.XFlush(robot.display)
        time.sleep(.3)
        robot.key('s', ('Control_L',))
        wait(lambda: visible_count(drawing) == 1, condition='saved rectangle on disk')
        saved = json.loads(drawing.read_text())
        element = next(element for element in saved['elements'] if not element.get('isDeleted', False))
        assert element['type'] == 'rectangle', element
        assert all(math.isfinite(element[key]) for key in ['x', 'y', 'width', 'height']), element
        assert abs(element['width'] - 200) < 2 and abs(element['height'] - 120) < 2, element
        assert saved['nativeFixture'] == seed['nativeFixture']
        assert saved['files'] == seed['files']
        report['rectangle'] = {key: element[key] for key in ['id', 'type', 'x', 'y', 'width', 'height']}
        report['checks'].extend(['XTest R + primary drag creates rectangle with measured dimensions',
                                 'Ctrl+S persists valid Excalidraw scene and unknown source fields'])
        capture('rectangle-saved')
        robot.key('z', ('Control_L',))
        time.sleep(.1)
        robot.key('s', ('Control_L',))
        wait(lambda: visible_count(drawing) == 0)
        report['checks'].append('Ctrl+Z and Ctrl+S persist an empty scene')
        capture('rectangle-undone')
        robot.key('z', ('Control_L', 'Shift_L'))
        time.sleep(.1)
        robot.key('s', ('Control_L',))
        wait(lambda: visible_count(drawing) == 1)
        assert json.loads(drawing.read_text())['elements'] == saved['elements']
        report['checks'].append('Ctrl+Shift+Z and Ctrl+S restore exact element data')
        capture('rectangle-redone')
        # Closing the tab must not remove the project link.
        robot.key('w', ('Control_L',))
        time.sleep(.15)
        close_window('draw-and-save')
        persisted = json.loads(session.read_text())
        assert str(drawing) not in persisted['tabs'], persisted['tabs']
        catalog_files = list(profile.with_suffix('.drawings').glob('*.json'))
        assert len(catalog_files) == 1, catalog_files
        catalog = json.loads(catalog_files[0].read_text())
        assert catalog == {'version': 1, 'project': str(a), 'paths': [str(drawing)]}, catalog
        report['checks'].append('Closing drawing tab preserves its project catalog entry')
        session, paths = launch('restore-a', a)
        assert paths == [str(drawing)], paths
        open_drawings_panel()
        wait_for_row(drawing)
        wait_for_row(discovered)
        capture('project-a-drawings')
        close_window('restore-a')
        assert json.loads(session.read_text())['tabs'] == [str(drawing)]
        report['checks'].append('Registered drawing restores its tab and nested on-disk drawing lists without opening')

        session, paths = launch('open-b', b)
        assert paths == [], paths
        open_drawings_panel()
        empty = 'Nenhum desenho neste projeto'
        wait(lambda: find(empty, panel=True), condition='empty project drawing panel')
        assert find('Novo desenho', panel=True) and find('Criar primeiro desenho', panel=True)
        assert not find(drawing.name, panel=True, row=True)
        assert not find(discovered.name, panel=True, row=True)
        capture('project-b-empty')
        report['checks'].append('Empty project has both create actions and no drawings from project A')

        first = b / 'drawings/Sem título.excalidraw'
        second = b / 'drawings/Sem título 2.excalidraw'
        for expected in [first, second]:
            click('Novo desenho', panel=True)
            wait(lambda: visible_count(expected) == 0, condition=f'new scene at {expected.name}')
            assert json.loads(expected.read_text())['type'] == 'excalidraw'
            wait_for_row(expected)
            wait(lambda: find(expected.name), condition=f'new tab for {expected.name}')
        assert not find(empty, panel=True)
        capture('project-b-created')
        report['checks'].append('Two clicks on Novo desenho create distinct scene files and open their tabs')
        # Reopen by row after closing the active tab, so a visible label alone cannot pass.
        robot.key('w', ('Control_L',))
        wait(lambda: not find(second.name), condition='closed second drawing tab')
        click(second.name, panel=True, row=True)
        wait(lambda: find(second.name), condition='second drawing tab reopened from inventory')
        click('Desenhos · Excalidraw')
        wait(lambda: not find('Desenhos', panel=True), condition='hidden Desenhos panel')
        added_while_hidden = b / 'external-new.excalidraw'
        added_while_hidden.write_bytes(discovered.read_bytes())
        open_drawings_panel()
        wait_for_row(added_while_hidden)
        close_window('open-b')
        persisted = json.loads(session.read_text())
        assert set(persisted['tabs']) == {str(first), str(second)}, persisted['tabs']
        assert persisted['active'] == str(second), persisted['active']
        report['checks'].append('Closing a tab keeps the drawing listed and its row reopens the exact file')
        report['checks'].append('Revealing the hidden panel discovers a newly added file without opening its tab')

        session, paths = launch('return-a', a)
        assert paths == [str(drawing)], paths
        open_drawings_panel()
        wait_for_row(discovered)
        assert not find(first.name, panel=True, row=True)
        assert not find(second.name, panel=True, row=True)
        assert not find(added_while_hidden.name, panel=True, row=True)
        click(discovered.name, panel=True, row=True)
        wait(lambda: find(discovered.name), condition='nested drawing tab opened from inventory')
        capture('project-a-opened-existing')
        close_window('return-a')
        persisted = json.loads(session.read_text())
        assert set(persisted['tabs']) == {str(drawing), str(discovered)}, persisted['tabs']
        assert persisted['active'] == str(discovered), persisted['active']
        report['checks'].append('A/B/A restores only A, and nested discovery opens the original file')

        workspace = base / 'team.code-workspace'
        workspace.write_text(json.dumps({'folders': [{'path': a.name}, {'path': b.name}]}))
        excluded = base / 'outside-roots.excalidraw'
        excluded.write_bytes(discovered.read_bytes())
        session, paths = launch('multi-root', workspace)
        assert not paths, paths
        open_drawings_panel()
        for path in [drawing, discovered, first, second]:
            wait_for_row(path)
        assert not find(excluded.name, panel=True, row=True)
        capture('workspace-drawings')
        click(first.name, panel=True, row=True)
        wait(lambda: find(first.name), condition='drawing tab from second workspace root')
        click('Mais ações de desenhos', panel=True)
        click('Novo desenho com nome…')
        click(role='combo box')
        click(str(b))
        named_path = Path('docs/native-workflow.excalidraw')
        fill('Caminho do novo desenho', named_path.as_posix())
        click('Criar desenho')
        named = b / named_path
        wait(lambda: visible_count(named) == 0, condition='named scene in second workspace root')
        assert not (a / named_path).exists()
        wait_for_row(named)
        wait(lambda: find(named.name), condition='named drawing tab')
        close_window('multi-root')
        persisted = json.loads(session.read_text())
        assert set(persisted['tabs']) == {str(first), str(named)}, persisted['tabs']
        assert persisted['active'] == str(named), persisted['active']
        report['checks'].append('Declarative workspace inventories both roots, excludes its parent and opens a drawing from its second root')
        report['checks'].append('Named creation uses the workspace folder selected in the dialog')
        assert json.loads(drawing.read_text())['elements'] == saved['elements']
        assert json.loads(discovered.read_text()) == seed
        report['success'] = True
    except Exception as error:
        report['failure'] = {'kind': type(error).__name__, 'message': str(error),
                             'traceback': traceback.format_exc()}
        if app is not None and app.poll() is None and robot.window:
            try:
                capture('failure')
            except Exception:
                pass
        raise
    finally:
        if app is not None and app.poll() is None:
            os.killpg(app.pid, signal.SIGTERM)
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(app.pid, signal.SIGKILL)
                app.wait(timeout=5)
        robot.x.XCloseDisplay(robot.display)
        shutil.rmtree(base)
        report['private_profile_removed'] = not base.exists()
        (out / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    print(f'Native drawing checks passed: {len(report["checks"])}', flush=True)


if __name__ == '__main__':
    raise SystemExit(main())
