import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:app_engine/meshine.dart';
import 'package:app_engine/runtime_session.dart';
import 'package:app_engine/runtime_tree.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final directory = Platform.environment['BUNDLES'];
  if (directory != null) {
    testWidgets('process count disappears when access is revoked and returns after recovery', (tester) async {
      final samples = jsonDecode(File('$directory/processes.samples').readAsStringSync()) as List;
      final trace = jsonDecode(File('$directory/processes.trace').readAsStringSync()) as List;
      final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
      addTearDown(session.dispose);
      final steps = trace.where((pair) => pair[1]['tree'] != null).toList();
      expect(steps.length, samples.length);
      for (var i = 0; i < steps.length; i++) {
        final response = session.send(steps[i][0]);
        await tester.pumpWidget(
          Directionality(
            textDirection: TextDirection.ltr,
            child: RuntimeTree(tree: response['tree'], onCommand: (_) => fail('Read-only view emitted a command')),
          ),
        );
        final expected = i == 1 ? 'Resource Monitor unavailable' : 'Processes: ${samples[i]['total']}';
        expect(tester.widget<Text>(find.byType(Text)).data, expected);
      }
    });
    for (final name in ['volume', 'directory', 'sensor', 'processes']) {
      test('native and WebAssembly agree on $name trees and effects', () {
        final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
        addTearDown(session.dispose);
        final trace = jsonDecode(File('$directory/$name.trace').readAsStringSync()) as List;
        expect(trace, isNotEmpty);
        for (final pair in trace) {
          final expected = pair[1] as Map<String, dynamic>;
          if (expected.containsKey('error')) {
            expect(
              () => session.send(pair[0]),
              throwsA(isA<StateError>().having((e) => e.message, 'message', expected['error'])),
            );
          } else {
            expect(session.send(pair[0]), expected);
          }
        }
      });
    }
  }

  test('loads a resolved manifest from the connected host', () async {
    final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
    addTearDown(session.dispose);
    final result = await loadMeshineApp(
      session: session,
      id: 'example',
      grants: {},
      call: (procedure, args) async {
        expect(procedure, 'com.deskconn.manifest.get');
        expect(args, ['example']);
        return {
          'app': {'id': 'example'},
          'entry_screen': 'main',
          'screens': {
            'main': {
              'id': 'main',
              'body': {'type': 'text', 'text': 'Ready'},
            },
          },
        };
      },
    );
    expect(result['tree'], {'Text': 'Ready'});
  });
  test('oversized provider responses terminate the matching call', () {
    final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
    addTearDown(session.dispose);
    session.send({
      'op': 'load',
      'yaml': File('../../runtime/examples/directory.yaml').readAsStringSync(),
      'grants': {
        'files': {
          'service': {
            'id': 'files/1',
            'methods': {
              'list': {
                'args': ['string', 'integer'],
                'result': 'object',
              },
            },
          },
          'snapshot': {},
        },
      },
    });
    Object deep = [];
    for (var i = 0; i < 140; i++) {
      deep = [deep];
    }
    for (final value in ['€' * 400000, deep]) {
      final call = session.send({'op': 'click', 'id': 'home'})['calls'][0];
      final failed = session.send({
        'op': 'finish_call',
        'id': call['id'],
        'result': {'Ok': value},
      });
      expect(failed['tree']['Column'][2]['Text'], 'Result unavailable');
    }
  });

  test('rejected snapshots disable stale controls', () {
    final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
    addTearDown(session.dispose);
    final values = {
      'entries': ['a'],
    };
    session.send({
      'op': 'load',
      'yaml': 'state: {n: 0}\nbody: {type: button, id: go, text: Go, on: {click: n += 1}}',
      'grants': {
        'files': {
          'service': {
            'id': 'files/1',
            'properties': {
              'entries': {'type': 'list'},
            },
          },
          'snapshot': values,
        },
      },
    });
    Object deep = [];
    for (var i = 0; i < 140; i++) {
      deep = [deep];
    }
    for (final bad in [
      ['€' * 400000],
      deep,
    ]) {
      expect(
        () => session.send({
          'op': 'snapshot',
          'alias': 'files',
          'values': {'entries': bad},
        }),
        throwsStateError,
      );
      expect(() => session.send({'op': 'click', 'id': 'go'}), throwsStateError);
      session.send({'op': 'snapshot', 'alias': 'files', 'values': values});
      expect(session.send({'op': 'click', 'id': 'go'})['tree']['Button']['id'], 'go');
    }
  });
}
