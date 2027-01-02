import 'dart:async';
import 'dart:ffi' show DynamicLibrary;
import 'dart:io';

import 'package:app_engine/app_engine.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:meshine_runtime/property_app.dart';
import 'package:meshine_runtime/runtime_session.dart';
import 'package:path/path.dart' as p;

import 'src/fake_desktop.dart';
import 'src/workspace.dart';

void main() {
  final workspace = Workspace.find(Directory.current.path);
  runApp(PreviewApp(workspace: workspace));
}

class PreviewApp extends StatelessWidget {
  const PreviewApp({super.key, required this.workspace});

  final Workspace? workspace;

  @override
  Widget build(BuildContext context) {
    final workspace = this.workspace;
    return MaterialApp(
      title: 'App Engine preview',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
      home: workspace == null
          ? const Scaffold(body: Center(child: Text('Run the preview from inside the app-engine repository.')))
          : PreviewPage(workspace: workspace),
    );
  }
}

/// Controls on the left, the app drawn on a phone on the right, as ARCHITECTURE.md describes.
class PreviewPage extends StatefulWidget {
  const PreviewPage({super.key, required this.workspace});

  final Workspace workspace;

  @override
  State<PreviewPage> createState() => _PreviewPageState();
}

class _PreviewPageState extends State<PreviewPage> {
  final _desktop = FakeDesktop();
  StreamSubscription<void>? _watcher;

  List<String> _apps = const [];
  String? _appName;
  LoadedApp? _loaded;
  String? _screenId;
  String? _error;
  Map<String, bool> _capabilities = {};

  /// The shown screen in the Rust runtime, run by the same controller the mobile app uses.
  PropertyApp? _running;
  PropertyAppState? _state;

  /// Bumped on every reload, so the phone starts the screen afresh with the new files.
  int _generation = 0;
  DateTime? _reloadedAt;

  @override
  void initState() {
    super.initState();
    _apps = widget.workspace.apps();
    _appName = _apps.contains('examples/gallery') ? 'examples/gallery' : _apps.firstOrNull;
    _load();
    _watcher = widget.workspace.changes().listen((_) => _reload());
  }

  @override
  void dispose() {
    _watcher?.cancel();
    _running?.close();
    _desktop.dispose();
    super.dispose();
  }

  void _reload() {
    if (!mounted) return;
    final apps = widget.workspace.apps();
    // Empty while examples/ is being changed (or a scan raced it): keep the current app.
    if (apps.isEmpty) return;
    setState(() => _apps = apps);
    if (!apps.contains(_appName)) {
      // The app's folder was renamed or deleted: show another one.
      setState(() => _chooseApp(apps.firstOrNull));
    } else {
      _load();
    }
  }

  /// Loads the chosen app from its folder. On a broken file the phone keeps the last good
  /// version and the error shows above it, so a typo while editing doesn't blank the screen.
  /// Loads it again even if no file changed with [reopen].
  void _load({bool reopen = false}) {
    final name = _appName;
    if (name == null) return;
    try {
      final loaded = LoadedApp.load(widget.workspace.appDirectory(name));
      // Nothing in this app changed (another app's file was saved): keep the screen as it is.
      if (!reopen && _error == null && _loaded != null && mapEquals(_loaded!.files, loaded.files)) return;
      final uses = loaded.data['uses'];
      if (uses is! Map<String, dynamic>) {
        throw const FormatException('app.yaml: uses is missing. An app without services needs uses: {}.');
      }
      final screenId = loaded.screens.containsKey(_screenId) ? _screenId : loaded.data['entry_screen'] as String;
      final capabilities = {for (final c in FakeDesktop.capabilitiesFor(uses)) c: _capabilities[c] ?? true};
      _open(loaded, screenId, capabilities);
      setState(() {
        _loaded = loaded;
        _error = null;
        _capabilities = capabilities;
        _screenId = screenId;
        _generation++;
        _reloadedAt = DateTime.now();
      });
      debugPrint('Loaded $name');
    } catch (e) {
      // Any mistake in the files shows above the phone, never as a crash.
      final message = switch (e) {
        FormatException() => e.message,
        StateError() => e.message,
        _ => e.toString(),
      };
      setState(() => _error = message);
      debugPrint('$name: $message');
    }
  }

  /// Opens the screen in the Rust runtime with the fake desktop's services. Throws and keeps
  /// the last screen when the runtime rejects it.
  void _open(LoadedApp loaded, String? screenId, Map<String, bool> capabilities) {
    final library = File(
      Platform.environment['MESHINE_RUNTIME'] ??
          p.join(widget.workspace.root, 'runtime/target/debug/libmeshine_runtime.so'),
    );
    if (!library.existsSync()) throw const FormatException('Run cargo build in runtime/ first.');
    RuntimeSession session() => RuntimeSession(DynamicLibrary.open(library.path));
    final id = loaded.data['app']['id'] as String;
    final bundle = {...loaded.data, 'entry_screen': screenId};
    final offered = [
      {'id': id, 'enabled': true, 'manifest': true, 'requires': bundle['requires']},
      for (final entry in capabilities.entries)
        {'id': entry.key, 'enabled': entry.value, 'key_exchange': FakeDesktop.keyExchange},
    ];

    // The controller only reports that an app failed, so load it here first for the reason.
    final check = session();
    try {
      final access =
          check.send({
                'op': 'request_access',
                'id': id,
                'capabilities': offered,
                'optional': bundle['optional'],
              })['access']
              as List;
      check.send({
        'op': 'load_bundle',
        'id': id,
        'bundle': bundle,
        'providers': {if (access.isNotEmpty) FakeDesktop.describe: FakeDesktop.catalog},
      });
    } finally {
      check.dispose();
    }

    _running?.close();
    _running = PropertyApp(
      id: id,
      open: session,
      host: (
        capabilities: () async => offered,
        manifest: () async => bundle,
        invoke: (_, procedure, payload) => _desktop.call(procedure, payload),
      ),
      onState: (state) {
        // There is nothing to protect on a fake desktop.
        if (state is PropertyConsent) return state.allow();
        setState(() {
          _state = state;
          // An error also makes the next save open the app again.
          if (state case PropertyFailed(:final error)) {
            _error = error is StateError ? error.message : '${error ?? 'The app stopped.'}';
          }
        });
      },
    );
  }

  void _chooseScreen(String? id) {
    // Kept when the runtime rejects the screen, so a reload opens it once it is fixed.
    _screenId = id;
    _load(reopen: true);
  }

  void _chooseCapabilities(Map<String, bool> capabilities) {
    setState(() => _capabilities = capabilities);
    _load(reopen: true);
  }

  void _chooseApp(String? name) {
    if (name == _appName) return;
    _appName = name;
    _screenId = null;
    _loaded = null;
    _running?.close();
    _running = null;
    _state = null;
    _capabilities = {};
    _desktop.clearCalls();
    _load();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(width: 460, child: _panel(context)),
          const VerticalDivider(width: 1),
          Expanded(
            child: ColoredBox(
              color: Theme.of(context).colorScheme.surfaceContainerLow,
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: FittedBox(child: _phone(context)),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _panel(BuildContext context) {
    final screens = _loaded?.screens.keys.toList() ?? const <String>[];
    return DefaultTabController(
      length: 2,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 16, 16, 0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('App Engine preview', style: Theme.of(context).textTheme.titleLarge),
            const SizedBox(height: 4),
            Text(
              _appName == null
                  ? 'No apps found in examples/.'
                  : _appName!.startsWith('installed/')
                  ? 'Installed on this machine: exactly what the phone gets. Change it with desk app register.'
                  : 'Edit any file in ${_appName!} and save: the phone reloads.',
              style: Theme.of(context).textTheme.bodySmall,
            ),
            const SizedBox(height: 16),
            Row(
              children: [
                Expanded(
                  child: DropdownButtonFormField<String>(
                    isExpanded: true,
                    // Keyed by what it offers, so it shows the current choice after a reload.
                    key: ValueKey('apps-${_apps.join(',')}-$_appName'),
                    initialValue: _appName,
                    decoration: const InputDecoration(labelText: 'App', border: OutlineInputBorder()),
                    items: [for (final a in _apps) DropdownMenuItem(value: a, child: Text(a))],
                    onChanged: (name) => setState(() => _chooseApp(name)),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: DropdownButtonFormField<String>(
                    isExpanded: true,
                    key: ValueKey('screens-$_appName-${screens.join(',')}-$_screenId'),
                    initialValue: screens.contains(_screenId) ? _screenId : null,
                    decoration: const InputDecoration(labelText: 'Screen', border: OutlineInputBorder()),
                    items: [for (final s in screens) DropdownMenuItem(value: s, child: Text(s))],
                    onChanged: _chooseScreen,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            if (_capabilities.isNotEmpty) ...[
              Text('Desktop supports', style: Theme.of(context).textTheme.labelLarge),
              Wrap(
                spacing: 8,
                children: [
                  for (final entry in _capabilities.entries)
                    FilterChip(
                      label: Text(entry.key),
                      selected: entry.value,
                      onSelected: (on) => _chooseCapabilities({..._capabilities, entry.key: on}),
                    ),
                ],
              ),
              const SizedBox(height: 4),
            ],
            _desktopState(context),
            const TabBar(
              tabs: [
                Tab(text: 'YAML'),
                Tab(text: 'Calls'),
              ],
            ),
            Expanded(child: TabBarView(children: [_files(context), _calls(context)])),
          ],
        ),
      ),
    );
  }

  /// The fake desktop's state, and a way to unlock it, as you would at the desktop.
  Widget _desktopState(BuildContext context) {
    return ListenableBuilder(
      listenable: _desktop,
      builder: (context, _) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(
          children: [
            Expanded(
              child: Text(
                'Fake desktop: ${_desktop.locked ? 'locked' : 'unlocked'} · volume ${_desktop.volume}'
                ' · brightness ${_desktop.brightness}'
                ' · ${_desktop.muted ? 'muted' : 'sound on'} · ${_desktop.playing ? 'playing' : 'paused'}',
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ),
            if (_desktop.locked) TextButton(onPressed: _desktop.unlock, child: const Text('Unlock')),
          ],
        ),
      ),
    );
  }

  Widget _files(BuildContext context) {
    final files = _loaded?.files ?? const <String, String>{};
    final mono = Theme.of(context).textTheme.bodySmall?.copyWith(fontFamily: 'monospace', height: 1.4);
    return ListView(
      padding: const EdgeInsets.symmetric(vertical: 8),
      children: [
        for (final entry in files.entries)
          ExpansionTile(
            title: Text(entry.key, style: const TextStyle(fontFamily: 'monospace')),
            leading: IconButton(
              tooltip: 'Open in editor',
              icon: const Icon(Icons.edit_outlined, size: 18),
              onPressed: () => _openInEditor(entry.key),
            ),
            initiallyExpanded: entry.key != 'app.yaml',
            tilePadding: EdgeInsets.zero,
            childrenPadding: const EdgeInsets.only(bottom: 8),
            expandedAlignment: Alignment.topLeft,
            children: [SelectableText(entry.value, style: mono)],
          ),
      ],
    );
  }

  /// Opens [file] of the current app with the desktop's default app for it.
  Future<void> _openInEditor(String file) async {
    final name = _appName;
    if (name == null) return;
    try {
      await Process.start('xdg-open', [p.join(widget.workspace.appDirectory(name), file)]);
    } on ProcessException catch (e) {
      if (mounted) setState(() => _error = 'Could not open $file: ${e.message}');
    }
  }

  Widget _calls(BuildContext context) {
    final mono = Theme.of(context).textTheme.bodySmall?.copyWith(fontFamily: 'monospace');
    return ListenableBuilder(
      listenable: _desktop,
      builder: (context, _) {
        final calls = _desktop.calls.reversed.toList();
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Align(
              alignment: Alignment.centerRight,
              child: TextButton(onPressed: _desktop.clearCalls, child: const Text('Clear')),
            ),
            Expanded(
              child: ListView.builder(
                itemCount: calls.length,
                itemBuilder: (context, i) {
                  final call = calls[i];
                  final t = call.time;
                  final time = '${_two(t.hour)}:${_two(t.minute)}:${_two(t.second)}';
                  final arg = ' (${call.payload})';
                  final answer = call.error != null ? 'error: ${call.error}' : '→ ${call.result}';
                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 3),
                    child: Text('$time  ${call.procedure}$arg  $answer', style: mono),
                  );
                },
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _phone(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (_error != null)
          Container(
            width: 390,
            margin: const EdgeInsets.only(bottom: 12),
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: Theme.of(context).colorScheme.errorContainer,
              borderRadius: BorderRadius.circular(8),
            ),
            child: Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.onErrorContainer)),
          ),
        Container(
          width: 390,
          height: 780,
          padding: const EdgeInsets.all(10),
          decoration: BoxDecoration(color: Colors.black, borderRadius: BorderRadius.circular(44)),
          child: ClipRRect(
            borderRadius: BorderRadius.circular(34),
            child: Theme(
              data: ThemeData(colorSchemeSeed: Colors.blue, useMaterial3: true),
              child: Scaffold(
                appBar: AppBar(title: Text(_loaded?.data['app']['name'] as String? ?? '')),
                body: switch (_state) {
                  PropertyReady(:final tree, :final send) => SingleChildScrollView(
                    key: ValueKey('$_appName/$_screenId/$_generation'),
                    padding: const EdgeInsets.all(16),
                    child: RuntimeTree(tree: tree, onCommand: send),
                  ),
                  PropertyFailed() || PropertyOutdated() => const Center(child: Text('The app stopped')),
                  null => const Center(child: Text('No screen to show')),
                  _ => const Center(child: CircularProgressIndicator()),
                },
              ),
            ),
          ),
        ),
        const SizedBox(height: 8),
        if (_reloadedAt != null)
          Text(
            'Loaded ${_two(_reloadedAt!.hour)}:${_two(_reloadedAt!.minute)}:${_two(_reloadedAt!.second)}',
            style: Theme.of(context).textTheme.bodySmall,
          ),
      ],
    );
  }
}

String _two(int n) => n.toString().padLeft(2, '0');
