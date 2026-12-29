import 'expand.dart';

/// A manifest app as deskconn-userd's manifest.get returns it: app.yaml with its screens
/// resolved to a map by id, and each include of the app's own files replaced by the included
/// block under `block`. Includes of app-engine's blocks are expanded here (see [expandBlocks]).
class ManifestApp {
  ManifestApp(Map<String, dynamic> data) : data = expandBlocks(data);

  final Map<String, dynamic> data;

  Map<String, dynamic> get _app => (data['app'] as Map?)?.cast<String, dynamic>() ?? const {};

  String get id => _app['id']?.toString() ?? '';

  String get name => _app['name']?.toString() ?? id;

  String get keyExchange => (data['api'] as Map?)?['key_exchange']?.toString() ?? '';

  Map<String, dynamic>? screen(String id) => (data['screens'] as Map?)?[id] as Map<String, dynamic>?;

  Map<String, dynamic>? get entryScreen => screen(data['entry_screen']?.toString() ?? '');
}
