import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:app_engine/runtime_session.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('counter trace and session lifetime', () {
    final library = DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!);
    final yaml = File('../../runtime/examples/counter.yaml').readAsStringSync();
    final trace = jsonDecode(File('../../runtime/fixtures/counter.json').readAsStringSync()) as List;
    for (var i = 0; i < 20; i++) {
      final session = RuntimeSession(library);
      try {
        expect(() => session.send({'op': 'load', 'yaml': 'invalid'}), throwsStateError);
        expect(session.send({'op': 'load', 'yaml': yaml})['tree'], trace.first[1]);
        for (final pair in trace) {
          final expected = pair[1];
          if (expected is String) {
            expect(
              () => session.send(pair[0]),
              throwsA(isA<StateError>().having((e) => e.message, 'message', expected)),
            );
          } else {
            expect(session.send(pair[0]), {'tree': expected, 'calls': [], 'writes': []});
          }
        }
      } finally {
        session.dispose();
      }
      session.dispose();
      expect(() => session.send({'op': 'render'}), throwsStateError);
    }
  });
}
