import 'dart:io';

import 'package:app_engine/app_engine.dart';
import 'package:app_engine_preview/main.dart';
import 'package:app_engine_preview/src/fake_desktop.dart';
import 'package:app_engine_preview/src/workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  final found = Workspace.find(Directory.current.path)!;
  // The Remote Control here still uses blocks.
  final workspace = Workspace(found.root, installedDirectory: p.absolute('test/apps'));

  group('Workspace', () {
    test('finds the repository and its example apps', () {
      expect(Directory(p.join(workspace.root, 'blocks')).existsSync(), isTrue);
      expect(workspace.apps(), containsAll(['examples/gallery', 'examples/hello-world', 'examples/remote-control']));
    });

    test('loads every example the way the desktop resolves it', () {
      // Only the examples: what is installed differs from machine to machine.
      for (final name in workspace.apps().where((a) => a.startsWith('examples/'))) {
        final loaded = LoadedApp.load(workspace.appDirectory(name));
        final app = ManifestApp(loaded.data);
        expect(app.entryScreen, isNotNull, reason: name);
        expect(loaded.files.keys, contains('app.yaml'), reason: name);
      }
    });

    test('lists the capabilities Remote Control checks', () {
      final loaded = LoadedApp.load(workspace.appDirectory('installed/remote-control'));
      expect(capabilitiesUsed(loaded.data), ['screen', 'brightness', 'audio', 'media-player']);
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

    test("puts the app's own includes under block and leaves app-engine blocks", () {
      write('app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [screens/home.yaml]\n');
      write('screens/home.yaml', '''
id: home
layout:
  children:
    - include: ../parts/hello.yaml
    - include: app-engine/blocks/button.yaml
      label: Hi
''');
      write('parts/hello.yaml', 'component: {type: text, text: Hello}\n');

      final loaded = LoadedApp.load(dir.path);
      final children = (loaded.data['screens']['home']['layout']['children'] as List).cast<Map>();
      expect(children[0], {
        'block': {
          'component': {'type': 'text', 'text': 'Hello'},
        },
      });
      expect(children[1]['include'], 'app-engine/blocks/button.yaml');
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
      Directory(p.join(dir.path, 'blocks')).createSync();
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

    test('keeps state between calls and records them', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      expect(await desktop.call('${rc}screen.islocked', null), isFalse);
      await desktop.call('${rc}screen.lock', null);
      expect(await desktop.call('${rc}screen.islocked', null), isTrue);
      expect(await desktop.call('${rc}screen.brightness.set', 69.6), 70);
      expect(await desktop.call('${rc}screen.brightness.get', null), 70);
      expect(await desktop.call('${rc}audio.togglemute', null), isTrue);
      expect(desktop.calls.map((c) => c.procedure).last, '${rc}audio.togglemute');
      expect(await desktop.call('com.example.unknown', null), isNull);
    });

    test('previous from the first track wraps to the last', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      await desktop.call('${rc}mpris.previous', null);
      final players = await desktop.call('${rc}mpris.players', null) as Map;
      expect(players['spotify']['title'], 'Blue Monday');
    });

    test('a call still waiting when the preview closes ends quietly', () async {
      final desktop = FakeDesktop()..latency = const Duration(milliseconds: 20);
      final pending = desktop.call('${rc}screen.islocked', null);
      desktop.dispose();
      await expectLater(pending, throwsA(isA<StateError>()));
    });

    test('a bad argument is an error the phone sees', () async {
      final desktop = FakeDesktop()..latency = Duration.zero;
      await expectLater(desktop.call('${rc}screen.brightness.set', 'high'), throwsA(isA<StateError>()));
      expect(desktop.calls.single.error, isNotNull);
    });
  });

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

  testWidgets('draws Remote Control on the phone with the fake desktop', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);

    await tester.runAsync(() async {
      await tester.pumpWidget(PreviewApp(workspace: workspace));
      await Future<void>.delayed(const Duration(milliseconds: 400));
    });
    await tester.pump();

    await tester.tap(find.text('examples/gallery').first);
    await tester.pumpAndSettle();
    await tester.runAsync(() async {
      await tester.tap(find.text('installed/remote-control').last);
      await tester.pump();
      await Future<void>.delayed(const Duration(milliseconds: 400));
    });
    await tester.pumpAndSettle();

    expect(find.text('Remote Control'), findsWidgets);
    expect(find.text('Lock screen'), findsOneWidget);
    expect(find.text('Brightness'), findsOneWidget);

    // Turning a capability off hides its block, as on a desktop without it.
    await tester.tap(find.widgetWithText(FilterChip, 'brightness'));
    await tester.pump();
    expect(find.text('Brightness'), findsNothing);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('keeps working when the shown screen or app folder is renamed', (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);

    final dir = Directory.systemTemp.createTempSync('preview_rename');
    addTearDown(() => dir.deleteSync(recursive: true));
    Directory(p.join(dir.path, 'blocks')).createSync();
    void write(String name, String text) {
      File(p.join(dir.path, 'examples', name))
        ..parent.createSync(recursive: true)
        ..writeAsStringSync(text);
    }

    write('a/app.yaml', 'app: {id: a, name: A}\nentry_screen: home\nscreens: [home.yaml, more.yaml]\n');
    write('a/home.yaml', 'id: home\n');
    write('a/more.yaml', 'id: more\n');
    write('b/app.yaml', 'app: {id: b, name: B}\nentry_screen: home\nscreens: [home.yaml]\n');
    write('b/home.yaml', 'id: home\n');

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

    write('a/more.yaml', 'id: other\n');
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
