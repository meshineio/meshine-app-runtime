import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:meshine_runtime/runtime_session.dart';

Future<void> main() async {
  final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
  try {
    final load = jsonDecode(File('integration/properties/load.json').readAsStringSync());
    session.send({
      'op': 'request_access',
      'id': 'controls',
      'capabilities': [
        {
          'id': 'controls',
          'enabled': true,
          'manifest': true,
          'requires': ['audio-volume'],
        },
        {'id': 'audio-volume', 'enabled': true, 'key_exchange': 'com.deskconn.remotecontrol.key.exchange'},
      ],
    });
    load['providers'] = {'com.deskconn.remotecontrol.runtime.describe': jsonDecode(stdin.readLineSync()!)};
    final routes = propertyRoutes(session.send(load), (capability, route, payload) async {
      stdout.writeln(jsonEncode({'capability': capability, 'route': route, 'payload': payload}));
      return jsonDecode(stdin.readLineSync()!);
    });
    final model = routes.keys.single;
    for (final (value, expected) in [(null, 50), (75, 75), (90, 25)]) {
      final response = session.send(
        value == null ? {'op': 'poll_property', 'model': model} : {'op': 'edit', 'model': model, 'value': value},
      );
      final done = session.send(await completeProperty(response['properties'][0], routes));
      final slider = done['tree']['Slider'];
      final status = slider['status'];
      if (slider['value'] != expected || (expected == 25 ? status['Error'] == null : status != 'Ready')) {
        throw StateError('Unexpected slider state: $slider');
      }
    }
  } finally {
    session.dispose();
  }
}
