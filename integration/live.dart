import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:meshine_runtime/property_app.dart';
import 'package:meshine_runtime/runtime_session.dart';

Future<void> main() async {
  final replies = StreamIterator(stdin.transform(utf8.decoder).transform(const LineSplitter()));
  Future<Object?> call(String keyExchange, String procedure, Object? payload) async {
    stdout.writeln(jsonEncode({'keyExchange': keyExchange, 'procedure': procedure, 'payload': payload}));
    if (!await replies.moveNext()) throw StateError('Host disconnected');
    final reply = jsonDecode(replies.current);
    if (reply['error'] != null) throw StateError(reply['error']);
    return reply['result'];
  }

  var shown = false;
  final done = Completer<void>();
  void onState(PropertyAppState state) {
    switch (state) {
      case PropertyConsent(:final writable, :final allow):
        if (writable) throw StateError('Expected a read-only app');
        allow();
      case PropertyReady(:final tree) when !shown:
        final rows = tree['Column'] as List;
        if (!rows[0]['Text'].startsWith('Processes: ') ||
            !rows[1]['Keyed']['child']['Column'][1]['Text'].endsWith(' MiB')) {
          throw StateError('Missing process data');
        }
        shown = true;
        stdout.writeln(jsonEncode({'shown': shown}));
      case PropertyFailed():
        shown ? done.complete() : done.completeError(StateError('Failed before showing processes'));
      default:
    }
  }

  PropertyApp(
    id: 'processes',
    open: () => RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!)),
    host: (
      capabilities: () => call('com.deskconn.key.exchange', 'com.deskconn.capabilities.list', null),
      manifest: () => call('', 'com.deskconn.manifest.get', 'processes'),
      invoke: call,
    ),
    onState: onState,
  );
  await done.future;
  await replies.cancel();
}
