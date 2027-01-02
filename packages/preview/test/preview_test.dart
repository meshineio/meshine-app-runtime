import 'dart:io';

import 'package:app_engine_preview/main.dart';
import 'package:app_engine_preview/src/fake_desktop.dart';
import 'package:app_engine_preview/src/workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  final workspace = Workspace.find(Directory.current.path)!;

  group('Workspace', () {
    test('finds the repository and its example apps', () {
      expect(workspace.apps(), containsAll(['examples/gallery', 'examples/hello-world', 'examples/remote-control']));
    });

    test('loads every example the way the desktop resolves it', () {
      // Only the examples: what is installed differs from machine to machine.
      for (final name in workspace.apps().where((a) => a.startsWith('examples/'))) {
        final loaded = LoadedApp.load(workspace.appDirectory(name));
        expect(loaded.screens, contains(loaded.data['entry_screen']), reason: name);
        expect(loaded.files.keys, contains('app.yaml'), reason: name);
      }
    });
  });

  group('LoadedApp', () {
    late Directory dir;
    setUp(() => dir = Directory.systemTemp.createTempSync('preview_test'));
    tearDown(() => dir.deleteSync(recursive: true));

    void write(String name, String text) {
      final file = File(p.join(dir.path, name));
      file.parent.createSync(recursive: true);
      file.writeAsStringSync(text);
    }

    test("replaces an include with the file's fields", () {
      write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [screens/home.yaml]\n');
      write('screens/home.yaml', '''
id: home
body:
  type: column
  children:
    - include: ../parts/hello.yaml
      text: Hi
''');
      write('parts/hello.yaml', 'type: text\nif: shown\ntext: Hello\n');

      final loaded = LoadedApp.load(dir.path);
      expect(loaded.screens['home']['body']['children'], [
        {'type': 'text', 'if': 'shown', 'text': 'Hi'},
      ]);
      expect(loaded.files.keys, containsAll(['app.yaml', 'screens/home.yaml', 'parts/hello.yaml']));
    });

    test('names the file at fault', () {
      write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [screens/home.yaml]\n');
      write('screens/home.yaml', 'id: home\nlayout: [unclosed\n');
      expect(
        () => LoadedApp.load(dir.path),
        throwsA(isA<FormatException>().having((e) => e.message, 'message', startsWith('screens/home.yaml'))),
      );
    });

    test('lists installed apps after the examples', () {
      for (final name in ['examples/a', 'installed/rc']) {
        Directory(p.join(dir.path, name)).createSync(recursive: true);
        File(p.join(dir.path, name, 'app.yaml')).writeAsStringSync('x');
      }
      final workspace = Workspace(dir.path, installedDirectory: p.join(dir.path, 'installed'));
      expect(workspace.apps(), ['examples/a', 'installed/rc']);
      expect(workspace.appDirectory('installed/rc'), p.join(dir.path, 'installed', 'rc'));
    });

    test('lists an app folder that is a symlink', () {
      Directory(p.join(dir.path, 'real', 'a')).createSync(recursive: true);
      File(p.join(dir.path, 'real', 'a', 'app.yaml')).writeAsStringSync('x');
      Directory(p.join(dir.path, 'examples')).createSync();
      Link(p.join(dir.path, 'examples', 'linked')).createSync(p.join(dir.path, 'real', 'a'));
      expect(Workspace(dir.path).apps(), ['examples/linked']);
    });

    test('notices a saved file', () async {
      Directory(p.join(dir.path, 'examples', 'a')).createSync(recursive: true);
      final file = File(p.join(dir.path, 'examples', 'a', 'app.yaml'))..writeAsStringSync('one');
      final changed = Workspace(dir.path).changes(interval: const Duration(milliseconds: 20)).first;
      await Future<void>.delayed(const Duration(milliseconds: 50));
      file.writeAsStringSync('two, longer');
      await changed.timeout(const Duration(seconds: 2));
    });

    test("rejects what deskconnd rejects, naming the file", () {
      void expectProblem(String screen, String problem) {
        write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [home.yaml]\n');
        write('home.yaml', screen);
        expect(
          () => LoadedApp.load(dir.path),
          throwsA(isA<FormatException>().having((e) => e.message, 'message', contains(problem))),
          reason: screen,
        );
      }

      expectProblem('id: home\nblock: {include: ../outside.yaml}\n', "inside the app's directory");
      expectProblem('id: home\nblock: {include: part.yml}\n', 'only .yaml files');
      expectProblem('id: home\nblock: {include: 3}\n', 'home.yaml: include must be a path');
      expectProblem('id: home\n1: x\n', 'home.yaml: every key must be text');

      write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: home.yaml\n');
      expect(() => LoadedApp.load(dir.path), throwsA(isA<FormatException>()));
      write('app.yaml', 'app: {id: Bad_Id, name: A}\nentry_screen: home\nscreens: [home.yaml]\n');
      expect(() => LoadedApp.load(dir.path), throwsA(isA<FormatException>()));
    });

    test('rejects an include of itself', () {
      write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [home.yaml]\n');
      write('home.yaml', 'id: home\nblock: {include: home.yaml}\n');
      expect(() => LoadedApp.load(dir.path), throwsA(isA<FormatException>()));
    });
  });

  group('FakeDesktop', () {
    const rc = 'com.deskconn.remotecontrol.';
    const volume = '${rc}audio.volume.property';

    test('changes a property only from its latest revision', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      final first = await desktop.call(volume, null) as Map;
      expect(first['value'], 45);
      final edit = {'epoch': first['epoch'], 'base_revision': first['revision'], 'value': 70};
      final next = await desktop.call(volume, edit) as Map;
      expect((next['value'], next['revision']), (70, first['revision'] + 1));
      expect(await desktop.call(volume, edit), {...next, 'conflict': true});
      desktop.volume = 10;
      expect((await desktop.call(volume, null) as Map)['revision'], next['revision'] + 1);
      expect(desktop.calls, hasLength(2), reason: 'reads are not kept');
    });

    test('previous from the first track wraps to the last', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      await desktop.call('${rc}mpris.previous.method', ['fake']);
      expect((await desktop.call('${rc}mpris.media.snapshot', null) as Map)['title'], 'Blue Monday');
    });

    test('a call still waiting when the preview closes ends quietly', () async {
      final desktop = FakeDesktop()..latency = const Duration(milliseconds: 20);
      final pending = desktop.call(volume, null);
      desktop.dispose();
      await expectLater(pending, throwsA(isA<StateError>()));
    });

    test('a bad payload is an error the phone sees', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      await expectLater(desktop.call(volume, 'high'), throwsA(isA<StateError>()));
      expect(desktop.calls.single.error, isNotNull);
    });
  });

  // The fake desktop answers after a delay on the test's clock.
  Future<void> answer(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 200));
    }
  }

  testWidgets('runs the gallery in the Rust runtime and keeps it when an edit is invalid', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final dir = Directory.systemTemp.createTempSync('preview_gallery');
    addTearDown(() => dir.deleteSync(recursive: true));
    Link(p.join(dir.path, 'runtime')).createSync(p.join(workspace.root, 'runtime'));
    final source = workspace.appDirectory('examples/gallery');
    for (final name in ['app.yaml', 'screens/home.yaml']) {
      final file = File(p.join(dir.path, 'examples', 'gallery', name))..parent.createSync(recursive: true);
      file.writeAsStringSync(File(p.join(source, name)).readAsStringSync());
    }

    await tester.pumpWidget(PreviewApp(workspace: Workspace(dir.path)));
    await tester.pump();
    await tester.tap(find.text('Add one (0 of 5)'));
    await tester.pump();
    expect(find.text('Add one (1 of 5)'), findsOneWidget);

    final screen = File(p.join(dir.path, 'examples', 'gallery', 'screens', 'home.yaml'));
    screen.writeAsStringSync(screen.readAsStringSync().replaceFirst('type: switch', 'type: swich'));
    await tester.pump(const Duration(milliseconds: 600));
    await tester.pump();
    expect(find.textContaining('unknown variant `swich`'), findsOneWidget);
    expect(find.text('Add one (1 of 5)'), findsOneWidget);
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('opens the chosen screen once its file is fixed', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final dir = Directory.systemTemp.createTempSync('preview_fixed');
    addTearDown(() => dir.deleteSync(recursive: true));
    Link(p.join(dir.path, 'runtime')).createSync(p.join(workspace.root, 'runtime'));
    void write(String name, String text) => File(p.join(dir.path, 'examples', 'a', name))
      ..parent.createSync(recursive: true)
      ..writeAsStringSync(text);
    write('app.yaml', 'app: {id: a, name: A}\nuses: {}\nentry_screen: home\nscreens: [home.yaml, more.yaml]\n');
    write('home.yaml', 'id: home\nbody: {type: text, text: First screen}\n');
    write('more.yaml', 'id: more\nbody: {type: txt, text: Second screen}\n');

    await tester.pumpWidget(PreviewApp(workspace: Workspace(dir.path)));
    await tester.pump();
    await tester.tap(find.text('home').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('more').last);
    await tester.pumpAndSettle();
    expect(find.textContaining('unknown variant `txt`'), findsOneWidget);
    expect(find.text('First screen'), findsOneWidget);

    write('more.yaml', 'id: more\nbody: {type: text, text: Second screen}\n');
    await tester.pump(const Duration(milliseconds: 600));
    await tester.pump();
    expect(find.text('Second screen'), findsOneWidget);
    expect(find.textContaining('unknown variant'), findsNothing);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('shows why an app stopped or failed to load until it runs again', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final dir = Directory.systemTemp.createTempSync('preview_stopped');
    addTearDown(() => dir.deleteSync(recursive: true));
    Link(p.join(dir.path, 'runtime')).createSync(p.join(workspace.root, 'runtime'));
    void write(String name, String text) => File(p.join(dir.path, 'examples', 'a', name))
      ..parent.createSync(recursive: true)
      ..writeAsStringSync(text);
    String screen(String text) =>
        'id: home\nstate: {n: 9007199254740991}\nbody:\n  type: column\n  children:\n'
        '    - {type: text, text: $text}\n    - type: button\n      id: add\n      text: Add\n'
        '      on: {click: n += 9223372036854775807}\n    - {type: slider, model: out.volume, min: 0, max: 100}\n';
    write(
      'app.yaml',
      'app: {id: a, name: A}\noptional: [audio-volume]\nuses: {out: io.meshine.audio/1}\n'
          'entry_screen: home\nscreens: [home.yaml]\n',
    );
    write('home.yaml', screen('First'));
    await tester.pumpWidget(PreviewApp(workspace: Workspace(dir.path)));
    await answer(tester);
    await tester.tap(find.text('Add'));
    await tester.pump();
    expect(find.text('The app stopped'), findsOneWidget);
    expect(find.textContaining('overflow'), findsOneWidget);

    write('home.yaml', screen('Second version'));
    await answer(tester);
    expect(find.text('Second version'), findsOneWidget);
    expect(find.textContaining('overflow'), findsNothing);

    // A broken file still shows its error after a capability changes.
    write('home.yaml', screen('Third').replaceFirst('type: text', 'type: txt'));
    await answer(tester);
    await tester.tap(find.widgetWithText(FilterChip, 'audio-volume'));
    await answer(tester);
    expect(find.textContaining('unknown variant `txt`'), findsOneWidget);
    expect(find.text('Second version'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    await answer(tester);
  });

  testWidgets('runs Remote Control with the fake desktop', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(PreviewApp(workspace: Workspace(workspace.root)));
    await tester.pump();
    await tester.tap(find.text('examples/gallery').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('examples/remote-control').last);
    await answer(tester);

    expect(find.text('Midnight City'), findsOneWidget);
    expect(find.text('Volume: 45%'), findsOneWidget);
    await tester.tap(find.text('Mute'));
    await answer(tester);
    expect(find.text('Unmute'), findsOneWidget);
    expect(find.textContaining('· muted ·'), findsOneWidget);
    await tester.ensureVisible(find.text('Next'));
    await tester.tap(find.text('Next'));
    await answer(tester);
    expect(find.text('Dreams'), findsOneWidget);

    // Turning a capability off leaves out its controls, as on a desktop without it.
    expect(find.text('Brightness: 62%'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilterChip, 'brightness'));
    await answer(tester);
    expect(find.text('Brightness: 62%'), findsNothing);
    expect(find.text('Volume: 45%'), findsOneWidget);
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('keeps working when the shown screen or app folder is renamed', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);

    final dir = Directory.systemTemp.createTempSync('preview_rename');
    addTearDown(() => dir.deleteSync(recursive: true));
    Link(p.join(dir.path, 'runtime')).createSync(p.join(workspace.root, 'runtime'));
    void write(String name, String text) {
      File(p.join(dir.path, 'examples', name))
        ..parent.createSync(recursive: true)
        ..writeAsStringSync(text);
    }

    write('a/app.yaml', 'app: {id: a, name: A}\nuses: {}\nentry_screen: home\nscreens: [home.yaml, more.yaml]\n');
    write('a/home.yaml', 'id: home\nbody: {type: text, text: home}\n');
    write('a/more.yaml', 'id: more\nbody: {type: text, text: more}\n');
    write('b/app.yaml', 'app: {id: b, name: B}\nuses: {}\nentry_screen: home\nscreens: [home.yaml]\n');
    write('b/home.yaml', 'id: home\nbody: {type: text, text: home}\n');

    // The change check runs on the test's clock, and the fake desktop answers after a delay.
    Future<void> settle() async {
      await tester.pump(const Duration(milliseconds: 600));
      await tester.pump(const Duration(milliseconds: 600));
    }

    await tester.pumpWidget(PreviewApp(workspace: Workspace(dir.path)));
    await settle();

    expect(find.text('home'), findsWidgets, reason: 'initial');
    await tester.tap(find.text('home').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('more').last);
    await tester.pumpAndSettle();

    write('a/more.yaml', 'id: other\nbody: {type: text, text: other}\n');
    await settle();
    expect(tester.takeException(), isNull);
    expect(find.text('home'), findsWidgets, reason: 'after screen rename');

    Directory(p.join(dir.path, 'examples', 'a')).renameSync(p.join(dir.path, 'examples', 'c'));
    await settle();
    expect(tester.takeException(), isNull);
    expect(find.text('examples/b'), findsWidgets);

    await tester.pumpWidget(const SizedBox());
  });
}
