import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;
import 'package:yaml/yaml.dart';

/// Includes of app-engine's own blocks, which the renderer expands itself.
const _appEngineDirectory = 'app-engine/';

/// Where the preview finds apps: the repository's `examples/`, and the apps installed on this
/// machine (deskconnd's `~/.deskconn/manifests`), which are exactly what the phone gets.
class Workspace {
  Workspace(this.root, {this.installedDirectory});

  final String root;

  /// deskconnd's folder of registered apps, or null to list only the examples.
  final String? installedDirectory;

  String get examplesDirectory => p.join(root, 'examples');

  /// Each source of apps by the label it shows under, with its folder.
  Map<String, String> get sources => {'examples': examplesDirectory, 'installed': ?installedDirectory};

  /// Finds the repository by walking up from [start] to the folder that has `examples/` and
  /// `blocks/`, so the preview works from `packages/preview` or the repository root. Apps
  /// installed on this machine are listed too.
  static Workspace? find(String start) {
    final home = Platform.environment['HOME'];
    var directory = Directory(start).absolute;
    while (true) {
      if (Directory(p.join(directory.path, 'examples')).existsSync() &&
          Directory(p.join(directory.path, 'blocks')).existsSync()) {
        return Workspace(
          directory.path,
          installedDirectory: home == null ? null : p.join(home, '.deskconn', 'manifests'),
        );
      }
      final parent = directory.parent;
      if (parent.path == directory.path) return null;
      directory = parent;
    }
  }

  /// The apps as `<source>/<folder>`, such as `examples/remote-control` or
  /// `installed/remote-control`: each folder with an `app.yaml` in a source.
  List<String> apps() {
    final apps = <String>[];
    for (final MapEntry(key: label, value: path) in sources.entries) {
      final directory = Directory(path);
      if (!directory.existsSync()) continue;
      final List<FileSystemEntity> entries;
      try {
        entries = directory.listSync(followLinks: false);
      } on FileSystemException {
        continue; // The folder changed while it was read; the next check reads it again.
      }
      apps.addAll(
        [
          for (final entry in entries)
            if ((entry is Directory || (entry is Link && FileSystemEntity.isDirectorySync(entry.path))) &&
                File(p.join(entry.path, 'app.yaml')).existsSync())
              '$label/${p.basename(entry.path)}',
        ]..sort(),
      );
    }
    return apps;
  }

  /// The folder of [app], given as [apps] lists it.
  String appDirectory(String app) {
    final slash = app.indexOf('/');
    return p.join(sources[app.substring(0, slash)] ?? examplesDirectory, app.substring(slash + 1));
  }

  /// A fingerprint of every file in the sources: each path with its size and modified time.
  /// It changes when a file is saved, added, renamed or deleted, whatever way an editor saves.
  String fingerprint() {
    final entries = <String>[];
    try {
      for (final path in sources.values) {
        final directory = Directory(path);
        if (!directory.existsSync()) continue;
        // Links are followed so an app folder that is a symlink reloads too; a link loop ends
        // the scan with a FileSystemException below.
        for (final entry in directory.listSync(recursive: true)) {
          if (entry is! File) continue;
          final stat = entry.statSync();
          entries.add('${entry.path}|${stat.size}|${stat.modified.microsecondsSinceEpoch}');
        }
      }
    } on FileSystemException {
      // A folder was renamed or deleted mid-scan: report a change, and the next check settles.
      return 'changing';
    }
    entries.sort();
    return entries.join('\n');
  }

  /// Emits whenever a file in the sources changes, checking every [interval]. Checking is
  /// used rather than file watching, which misses saves on some systems and editors.
  Stream<void> changes({Duration interval = const Duration(milliseconds: 500)}) {
    late final StreamController<void> controller;
    Timer? timer;
    controller = StreamController<void>(
      onListen: () {
        var last = fingerprint();
        timer = Timer.periodic(interval, (_) {
          final now = fingerprint();
          if (now == last) return;
          last = now;
          controller.add(null);
        });
      },
      onCancel: () => timer?.cancel(),
    );
    return controller.stream;
  }
}

/// An app loaded from its folder as deskconnd's manifest.get returns it: `app.yaml`, with its
/// screens resolved to a map by id and each include of the app's own files replaced by that
/// file under `block`. The files it read are kept, for showing them beside the phone.
class LoadedApp {
  LoadedApp._(this.data, this.files);

  /// The resolved app, ready for the renderer's `ManifestApp`.
  final Map<String, dynamic> data;

  /// Each file the app is made of, by its path in the app folder, with its text.
  final Map<String, String> files;

  /// Loads the app in [directory] with deskconnd's checks, so an app that loads here also
  /// installs on a desktop. Throws a [FormatException] naming the file at fault when a file is
  /// missing, outside the app's folder, not `.yaml`, not valid YAML, or an app or screen field is
  /// wrong.
  static LoadedApp load(String directory) {
    final files = <String, String>{};
    final loading = <String>[];

    Map<String, dynamic> loadFile(String name) {
      _checkPath(name);
      if (loading.contains(name)) throw FormatException('$name includes itself');
      final file = File(p.join(directory, name));
      if (!file.existsSync()) throw FormatException("$name doesn't exist");
      final String text;
      try {
        text = file.readAsStringSync();
      } on FileSystemException catch (e) {
        throw FormatException('$name: ${e.message}');
      }
      files[name] = text;
      final Object? decoded;
      try {
        decoded = _plain(loadYaml(text));
      } on YamlException catch (e) {
        throw FormatException('$name: ${e.message}');
      } on JsonUnsupportedObjectError {
        throw FormatException('$name: every key must be text');
      }
      if (decoded is! Map<String, dynamic>) throw FormatException('$name is empty or not a map');

      loading.add(name);
      try {
        _walk(decoded, (node) {
          if (!node.containsKey('include')) return;
          final include = node['include'];
          if (include is! String) throw FormatException('$name: include must be a path');
          if (include.startsWith(_appEngineDirectory)) return;
          node.remove('include');
          node['block'] = loadFile(p.posix.normalize(p.posix.join(p.posix.dirname(name), include)));
        });
      } finally {
        loading.removeLast();
      }
      return decoded;
    }

    final root = loadFile('app.yaml');
    final app = root['app'];
    if (app is! Map || app['id'] is! String || !_appIdPattern.hasMatch(app['id'] as String)) {
      throw FormatException('app.yaml: app.id must match ${_appIdPattern.pattern}');
    }
    if (app['name'] is! String || (app['name'] as String).isEmpty) {
      throw const FormatException('app.yaml: app.name is missing');
    }
    final screenPaths = root['screens'];
    if (screenPaths is! List || screenPaths.any((s) => s is! String)) {
      throw const FormatException('app.yaml: screens must be a list of screen files');
    }
    final screens = <String, dynamic>{};
    for (final screenPath in screenPaths.cast<String>()) {
      final screen = loadFile(p.posix.normalize(screenPath));
      final id = screen['id'];
      if (id is! String || id.isEmpty) throw FormatException('$screenPath: id is missing');
      if (screens.containsKey(id)) throw FormatException('$screenPath: screen id $id is used twice');
      screens[id] = screen;
    }
    if (!screens.containsKey(root['entry_screen'])) {
      throw FormatException('app.yaml: entry_screen "${root['entry_screen']}" is not a screen');
    }
    root['screens'] = screens;
    return LoadedApp._(root, files);
  }

  /// deskconnd's app id rule.
  static final _appIdPattern = RegExp(r'^[a-z][a-z0-9-]{0,62}$');

  /// deskconnd's rule for the files an app is made of: inside the app's folder, and `.yaml`.
  static void _checkPath(String name) {
    if (p.posix.isAbsolute(name) || name == '..' || name.startsWith('../')) {
      throw FormatException("$name: files must be inside the app's directory");
    }
    if (p.posix.extension(name) != '.yaml') throw FormatException('$name: only .yaml files are allowed');
  }
}

/// [value] from YAML as plain maps and lists, as the renderer expects it from JSON.
Object? _plain(Object? value) => jsonDecode(jsonEncode(value));

/// Calls [visit] on every map in [node], parents before their children.
void _walk(Object? node, void Function(Map<String, dynamic>) visit) {
  if (node is Map<String, dynamic>) {
    visit(node);
    for (final child in node.values.toList()) {
      _walk(child, visit);
    }
  } else if (node is List) {
    for (final child in node) {
      _walk(child, visit);
    }
  }
}

/// The capabilities [node] checks, as `context.capabilities.<name>` in a `visible` bind, in
/// the order they appear, so the preview can offer a switch for each.
List<String> capabilitiesUsed(Object? node) {
  final names = <String>[];
  void visit(Object? value) {
    if (value is String) {
      for (final match in RegExp(r'context\.capabilities\.([A-Za-z0-9_-]+)').allMatches(value)) {
        if (!names.contains(match[1])) names.add(match[1]!);
      }
    } else if (value is Map) {
      value.values.forEach(visit);
    } else if (value is List) {
      value.forEach(visit);
    }
  }

  visit(node);
  return names;
}
